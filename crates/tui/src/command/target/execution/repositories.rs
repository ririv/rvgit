//! Review current branches and execute only the exact per-repository plans.
use super::Permit;
use crate::{Effect, Outcome, Screen, repository_list::selection::BranchAction, view::safe};
use anyhow::{Result, ensure};
use engine::{
    cancel::{Cancel, Cancelled},
    domain::{Publication, RepositoryResult},
    executor,
    operations::{mutation, pull, push, sync},
    service::{Service, group},
    tasks::{self, Outcome as TaskOutcome},
};
use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
};

#[derive(Debug)]
enum Target {
    Pull(pull::Plan),
    Push(push::PushPlan),
}

#[derive(Debug)]
enum Preparation {
    Ready(Target),
    Current,
    Blocked(String),
}

#[derive(Debug)]
struct Entry<T> {
    path: PathBuf,
    status: T,
}

#[derive(Debug)]
pub(crate) struct Plan {
    action: BranchAction,
    entries: Vec<Entry<Preparation>>,
}

#[derive(Debug)]
enum Execution {
    Applied(String),
    Current,
    Blocked(String),
    Failed(String),
    Interrupted(String),
    NotRun,
}

#[derive(Debug)]
pub(crate) struct Report {
    action: BranchAction,
    entries: Vec<Entry<Execution>>,
}

impl Screen {
    pub(super) fn prepare_repository_batch(
        &mut self,
        action: BranchAction,
        paths: Vec<PathBuf>,
        _permit: &Permit,
    ) {
        self.start_scoped(
            action.label(),
            Effect::RepositoryWrite,
            Some(tasks::Scope::Repositories {
                paths: paths.clone(),
            }),
            move |service, cancel, reporter| {
                let prepared = run_batch(
                    &service,
                    &paths,
                    &cancel,
                    |path| match reporter
                        .repository(&service, path, || prepare(action, &service, path, &cancel))
                    {
                        Ok(status) => status,
                        Err(error) => Preparation::Blocked(format!("{error:#}")),
                    },
                    Preparation::Blocked,
                )?;
                cancel.check()?;
                let entries = paths
                    .into_iter()
                    .zip(prepared)
                    .map(|(path, status)| Entry {
                        path,
                        status: status.expect("each repository was prepared"),
                    })
                    .collect();
                Ok(Outcome::RepositoryBatchPrepared(Box::new(Plan {
                    action,
                    entries,
                })))
            },
        );
    }

    pub(crate) fn execute_repository_batch(&mut self, plan: Plan) {
        let action = plan.action;
        let paths = plan
            .entries
            .iter()
            .map(|entry| entry.path.clone())
            .collect();
        self.start_scoped(
            action.label(),
            Effect::RepositoryWrite,
            Some(tasks::Scope::Repositories { paths }),
            move |service, cancel, reporter| {
                let targets = plan
                    .entries
                    .iter()
                    .filter_map(|entry| match &entry.status {
                        Preparation::Ready(target) => Some((entry.path.as_path(), target)),
                        Preparation::Current | Preparation::Blocked(_) => None,
                    })
                    .collect::<BTreeMap<_, _>>();
                let paths = targets
                    .keys()
                    .map(|path| path.to_path_buf())
                    .collect::<Vec<_>>();
                let completed = run_batch(
                    &service,
                    &paths,
                    &cancel,
                    |path| {
                        let result = reporter.repository(&service, path, || {
                            ensure_registered(&service, path)?;
                            targets[path].execute(action, &service, &cancel)
                        });
                        match result {
                            Ok(change) => Execution::Applied(change),
                            Err(error) if cancel.is_cancelled() => {
                                Execution::Interrupted(format!("{error:#}"))
                            }
                            Err(error) => Execution::Failed(format!("{error:#}")),
                        }
                    },
                    Execution::Failed,
                )?;
                let mut completed = paths.into_iter().zip(completed).collect::<BTreeMap<_, _>>();
                let entries = plan
                    .entries
                    .into_iter()
                    .map(|Entry { path, status }| {
                        let status = match status {
                            Preparation::Current => Execution::Current,
                            Preparation::Blocked(reason) => Execution::Blocked(reason),
                            Preparation::Ready(_) => match completed
                                .remove(&path)
                                .expect("execution slot for reviewed repository")
                            {
                                Some(execution) => execution,
                                None => Execution::NotRun,
                            },
                        };
                        Entry { path, status }
                    })
                    .collect();
                Ok(Outcome::RepositoryBatchCompleted(Box::new(Report {
                    action,
                    entries,
                })))
            },
        );
    }
}

fn run_batch<T: Send>(
    service: &Service,
    paths: &[PathBuf],
    cancel: &Cancel,
    run: impl Fn(&Path) -> T + Sync,
    failed: impl Fn(String) -> T,
) -> Result<Vec<Option<T>>> {
    let limit = service.store.config()?.max_concurrency;
    let mut results = paths.iter().map(|_| None).collect::<Vec<_>>();
    let groups = group(paths);
    for (index, result, _) in groups.failures {
        let RepositoryResult::Failed { error, .. } = result else {
            unreachable!("grouping failures are failed repository results");
        };
        results[index] = Some(failed(error));
    }
    let result = executor::run(groups.jobs, limit, cancel, run, |event| {
        if let executor::Event::Finished { index, value } = event {
            results[index] = Some(value);
        }
    });
    // 已完成的操作仍需报告。取消时只有尚未开始的项目保留空位。
    if !matches!(&result, Err(error) if error.is::<Cancelled>()) {
        result?;
    }
    Ok(results)
}

fn ensure_registered(service: &Service, path: &Path) -> Result<()> {
    ensure!(
        service
            .store
            .config()?
            .repositories
            .iter()
            .any(|registered| registered == path),
        i18n::tf!(RepositoryIsNotCurrentlyRegistered, path.display())
    );
    Ok(())
}

fn prepare(
    action: BranchAction,
    service: &Service,
    path: &Path,
    cancel: &Cancel,
) -> Result<Preparation> {
    ensure_registered(service, path)?;
    match action {
        BranchAction::Pull => {
            let mutation::Plan::Pull(plan) =
                service.prepare_mutation(path, mutation::Request::Pull, cancel)?
            else {
                unreachable!("pull request produces a pull plan");
            };
            Ok(match plan.update {
                pull::Update::Current => Preparation::Current,
                pull::Update::FastForward { .. } => Preparation::Ready(Target::Pull(plan)),
            })
        }
        BranchAction::Push => Ok(match service.prepare_fast_forward_push(path, cancel)? {
            Some(plan) => Preparation::Ready(Target::Push(plan)),
            None => Preparation::Current,
        }),
        BranchAction::Sync => {
            let mutation::Plan::Sync(plan) =
                service.prepare_mutation(path, mutation::Request::Sync, cancel)?
            else {
                unreachable!("sync request produces a sync plan");
            };
            Ok(match plan {
                sync::Plan::Current { .. } => Preparation::Current,
                sync::Plan::Unavailable { reason, .. } => {
                    Preparation::Blocked(reason.label().into())
                }
                sync::Plan::Pull(plan) => Preparation::Ready(Target::Pull(plan)),
                sync::Plan::Push(plan) => Preparation::Ready(Target::Push(plan)),
            })
        }
    }
}

impl Target {
    fn review(&self) -> String {
        match self {
            Self::Pull(plan) => {
                let commits = match plan.update {
                    pull::Update::FastForward { commits } => commits,
                    pull::Update::Current => unreachable!("current branch needs no pull"),
                };
                i18n::tf!(
                    SyncPullReview,
                    branch = safe(&plan.branch),
                    upstream = safe(plan.upstream().trim_start_matches("refs/remotes/")),
                    commits = commits,
                    oid = plan.oid
                )
            }
            Self::Push(plan) => {
                let target = plan.target();
                i18n::tf!(
                    SyncPushReview,
                    branch = safe(&target.branch),
                    remote = safe(&target.remote),
                    reference = safe(target.remote_ref.trim_start_matches("refs/heads/")),
                    commits = target.ahead_commits,
                    oid = target.local_oid
                )
            }
        }
    }

    fn execute(&self, action: BranchAction, service: &Service, cancel: &Cancel) -> Result<String> {
        let plan = match self {
            Self::Pull(plan) if action == BranchAction::Sync => {
                mutation::Plan::Sync(sync::Plan::Pull(plan.clone()))
            }
            Self::Pull(plan) => mutation::Plan::Pull(plan.clone()),
            Self::Push(plan) if action == BranchAction::Sync => {
                mutation::Plan::Sync(sync::Plan::Push(plan.clone()))
            }
            Self::Push(plan) => {
                return match service.push(plan, cancel)? {
                    Publication::Pushed { target } => Ok(sync::Change::Pushed { target }.detail()),
                    Publication::Failed { phase, error, .. } => {
                        anyhow::bail!(i18n::tf!(PhasePhaseError, phase = phase, error = error))
                    }
                };
            }
        };
        Ok(match service.mutate(&plan, cancel)? {
            mutation::Change::Pulled { branch, oid } => {
                sync::Change::Pulled { branch, oid }.detail()
            }
            mutation::Change::Synchronized { result } => result.detail(),
            _ => unreachable!("repository batch executes only pull and sync mutation plans"),
        })
    }
}

impl Plan {
    pub fn action(&self) -> BranchAction {
        self.action
    }

    pub fn ready(&self) -> bool {
        self.entries
            .iter()
            .any(|entry| matches!(entry.status, Preparation::Ready(_)))
    }

    pub fn blocked(&self) -> bool {
        self.entries
            .iter()
            .any(|entry| matches!(entry.status, Preparation::Blocked(_)))
    }

    pub fn review(&self) -> String {
        let mut lines = vec![self.action.label().to_owned()];
        for Entry { path, status } in &self.entries {
            let path = safe(&path.to_string_lossy());
            let detail = match status {
                Preparation::Ready(target) => {
                    format!("{}\n{}", i18n::tr!(RepositoryBatchReady), target.review())
                }
                Preparation::Current => i18n::tr!(RepositoryBatchCurrent).into(),
                Preparation::Blocked(reason) => {
                    format!("{} · {reason}", i18n::tr!(RepositoryBatchBlocked))
                }
            };
            lines.push(format!("{path}: {detail}"));
        }
        lines.join("\n\n")
    }
}

impl Report {
    pub fn action(&self) -> BranchAction {
        self.action
    }

    pub fn failed(&self) -> bool {
        self.entries
            .iter()
            .any(|entry| matches!(entry.status, Execution::Blocked(_) | Execution::Failed(_)))
    }

    fn interrupted(&self) -> bool {
        self.entries
            .iter()
            .any(|entry| matches!(entry.status, Execution::NotRun | Execution::Interrupted(_)))
    }

    pub fn summary(&self) -> String {
        let mut counts = [0; 6];
        for entry in &self.entries {
            let item = match entry.status {
                Execution::Applied(_) => 0,
                Execution::Current => 1,
                Execution::Blocked(_) => 2,
                Execution::Failed(_) => 3,
                Execution::Interrupted(_) => 4,
                Execution::NotRun => 5,
            };
            counts[item] += 1;
        }
        [
            i18n::tr!(TasksSuccess),
            i18n::tr!(RepositoryBatchCurrent),
            i18n::tr!(RepositoryBatchBlocked),
            i18n::tr!(Failed),
            i18n::tr!(TasksCancelled),
            i18n::tr!(RepositoryBatchNotRun),
        ]
        .into_iter()
        .zip(counts)
        .filter(|&(_, count)| count > 0)
        .map(|(label, count)| format!("{label} {count}"))
        .collect::<Vec<_>>()
        .join(" · ")
    }

    pub fn detail(&self) -> String {
        self.entries
            .iter()
            .map(|Entry { path, status }| {
                let text = match status {
                    Execution::Applied(change) => change.clone(),
                    Execution::Current => i18n::tr!(RepositoryBatchCurrent).into(),
                    Execution::Blocked(reason) => {
                        format!("{} · {reason}", i18n::tr!(RepositoryBatchBlocked))
                    }
                    Execution::Failed(reason) => format!("{} · {reason}", i18n::tr!(Failed)),
                    Execution::Interrupted(reason) => {
                        i18n::tf!(OperationInterruptedSomeWritesMayHaveCompleted, e = reason)
                    }
                    Execution::NotRun => i18n::tr!(RepositoryBatchNotRun).into(),
                };
                format!("{}: {text}", safe(&path.to_string_lossy()))
            })
            .collect::<Vec<_>>()
            .join("\n\n")
    }

    pub fn task_outcome(&self) -> TaskOutcome {
        let detail = self.detail();
        if self.interrupted() {
            TaskOutcome::Cancelled { detail }
        } else if self.failed() {
            TaskOutcome::failure(detail)
        } else {
            TaskOutcome::Succeeded { detail }
        }
    }
}
