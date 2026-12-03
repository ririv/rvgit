use super::*;
use std::path::Path;

fn clean(path: &str) -> RepositoryResult {
    RepositoryResult::Clean {
        synchronization: Default::default(),
        path: path.into(),
        branches_without_upstream: vec![],
        pushes: vec![],
    }
}
fn attention(path: &str) -> RepositoryResult {
    RepositoryResult::Attention {
        synchronization: Default::default(),
        path: path.into(),
        issues: Issues::new(
            Issue {
                kind: IssueKind::Dirty,
                detail: "modified".into(),
            },
            vec![],
        ),
        branches_without_upstream: vec![],
        pushes: vec![],
    }
}
fn failed(path: &str) -> RepositoryResult {
    RepositoryResult::Failed {
        path: path.into(),
        error: "repo fetch failed".into(),
        pushes: vec![],
    }
}
fn update(s: &mut Screen, result: RepositoryResult, at: &str, revision: u64) {
    s.merge_update(
        result.path().to_owned(),
        checks::Update {
            result,
            finished_at: chrono::DateTime::parse_from_rfc3339(at).unwrap(),
            revision,
        },
    );
}
fn paths(s: &Screen) -> Vec<PathBuf> {
    s.rows().into_iter().map(|row| row.path).collect()
}

#[test]
fn filters_distinguish_missing_results_failures_and_independent_upstream_push_records() {
    let mut no_upstream = clean(fixture_path!("/example/clean"));
    let RepositoryResult::Clean {
        branches_without_upstream,
        pushes,
        ..
    } = &mut no_upstream
    else {
        unreachable!()
    };
    branches_without_upstream.push(BranchWithoutUpstream {
        branch: "experiment".into(),
        reason: UpstreamReason::NotConfigured,
    });
    pushes.push(Publication::Pushed {
        target: PushTarget {
            branch: "main".into(),
            local_ref: "refs/heads/main".into(),
            local_oid: "a".repeat(40),
            remote: "origin".into(),
            remote_ref: "refs/heads/main".into(),
            remote_oid: engine::domain::RemoteTip::Existing("b".repeat(40)),
            ahead_commits: 1,
        },
    });
    let clean = clean(fixture_path!("/example/other"));
    let attention = attention(fixture_path!("/example/dirty"));
    let failed = failed(fixture_path!("/example/failed"));
    let results = [
        None,
        Some(&clean),
        Some(&attention),
        Some(&failed),
        Some(&no_upstream),
    ];
    for (filter, expected) in [
        (Filter::All, vec![0, 1, 2, 3, 4]),
        (Filter::Problems, vec![2, 3]),
        (Filter::Clean, vec![1, 4]),
        (Filter::Failed, vec![3]),
        (Filter::Unchecked, vec![0]),
        (Filter::WithoutUpstream, vec![4]),
        (Filter::Pushes, vec![4]),
    ] {
        assert_eq!(
            results
                .iter()
                .enumerate()
                .filter_map(|(index, result)| filter
                    .matches(*result, crate::repository_list::Status::of(*result))
                    .then_some(index))
                .collect::<Vec<_>>(),
            expected
        );
    }
}

#[test]
fn sorting_uses_status_name_full_path_or_per_repository_time_with_stable_ties() {
    let a = fixture_path!("/z/Alpha");
    let b = fixture_path!("/a/beta");
    let c = fixture_path!("/b/alpha");
    let d = fixture_path!("/a/中文");
    let (_home, mut s) = fixture([a, b, c, d].map(PathBuf::from).to_vec());
    update(&mut s, clean(a), "2026-10-23T10:00:00+08:00", 1);
    update(&mut s, failed(b), "2026-10-23T01:00:00Z", 2);
    update(&mut s, attention(c), "2026-10-23T02:00:00Z", 3);
    for (order, expected) in [
        (Order::Priority, [b, c, d, a]),
        (Order::Name, [c, a, b, d]),
        (Order::Path, [b, d, c, a]),
        (Order::Updated, [c, a, b, d]),
    ] {
        s.sort_repositories(order);
        assert_eq!(paths(&s), expected.map(PathBuf::from));
    }
    // 新的单仓库记录立即影响排序，不需要等待整轮报告或读取数据库。
    update(&mut s, clean(b), "2026-10-23T03:00:00Z", 4);
    assert_eq!(paths(&s), [b, c, a, d].map(PathBuf::from));
}

#[test]
fn updated_sort_includes_batch_results_and_prefers_newer_repository_observations() {
    let a = fixture_path!("/example/a");
    let b = fixture_path!("/example/b");
    let c = fixture_path!("/example/c");
    let (_home, mut s) = fixture([a, b, c].map(PathBuf::from).to_vec());
    s.snapshot.report = CachedReport::Available {
        scope: service::Scope::Current,
        report: Box::new(Report {
            schema_version: 3,
            repository_finished_at: [(a.into(), "2026-10-23T00:00:00Z".into())].into(),
            repository_revisions: BTreeMap::new(),
            push_policy: PushPolicy::Disabled,
            notifications: vec![],
            started_at: "2026-10-22T23:00:00Z".into(),
            finished_at: "2026-10-23T01:00:00Z".into(),
            status: ReportStatus::Clean,
            repositories: vec![clean(a), clean(b)],
            classification_updated_at: None,
            execution: None,
        }),
    };
    s.sort_repositories(Order::Updated);
    assert_eq!(paths(&s), [b, a, c].map(PathBuf::from));
    update(&mut s, clean(a), "2026-10-23T02:00:00Z", 1);
    assert_eq!(paths(&s), [a, b, c].map(PathBuf::from));
}

#[test]
fn list_menus_focus_current_options_cancel_without_changes_and_apply_from_empty_lists() {
    for language in [i18n::Language::English, i18n::Language::Chinese] {
        let _language = i18n::using(language);
        let (_home, mut s) = fixture(vec![
            fixture_path!("/z/beta").into(),
            fixture_path!("/a/alpha").into(),
        ]);
        s.focus(Some(fixture_path!("/z/beta").into()));
        let selected = s.selected_path();
        let mut configuration = s.service.store.config().unwrap();
        command(&mut s, "repos sort");
        assert_eq!(s.bar.text(), "/repos sort ");
        assert!(matches!(s.bar, bar::InputBar::Command { selected: 0, .. }));
        key(&mut s, KeyCode::Down);
        assert_eq!(s.order, Order::Priority);
        key(&mut s, KeyCode::Esc);
        assert_eq!(s.selected_path(), selected);
        assert_eq!(s.order, Order::Priority);
        command(&mut s, "repos sort name");
        assert_eq!(s.order, Order::Name);
        assert_eq!(s.selected_path(), selected);
        command(&mut s, "repos sort");
        assert!(
            matches!(s.bar, bar::InputBar::Command { menu: command::completion::Menu::Options(ref values), .. } if values.selected == 1)
        );
        for (width, height) in [(60, 18), (100, 28), (180, 36)] {
            let text = render(&mut s, width, height);
            assert!(
                text.lines()
                    .any(|line| line.contains("name") && line.contains('✓')),
                "{text}"
            );
            assert!(!text.contains("[✓]"), "{text}");
            assert!(!text.contains(i18n::tr!(RepositorySortCommand)), "{text}");
        }
        key(&mut s, KeyCode::Esc);
        command(&mut s, "repos filter failed");
        assert!(s.rows().is_empty());
        assert_eq!(s.selected_path(), None);
        assert!(render(&mut s, 60, 18).contains(i18n::tr!(RepositoryListNoMatches)));
        command(&mut s, "repos filter");
        assert!(
            matches!(s.bar, bar::InputBar::Command { menu: command::completion::Menu::Options(ref values), .. } if values.selected == 3)
        );
        // 参数候选中的 ↑ 与 Enter 可恢复全部。
        for _ in 0..3 {
            key(&mut s, KeyCode::Up);
        }
        key(&mut s, KeyCode::Enter);
        assert_eq!(s.filter, Filter::All);
        assert_eq!(s.selected_path(), Some(fixture_path!("/a/alpha").into()));
        wait(&mut s);
        configuration.view.repository_order = engine::state::view::RepositoryOrder::Name;
        assert_eq!(s.service.store.config().unwrap(), configuration);
        assert!(s.service.store.report().unwrap().is_none());
        assert!(s.repository_tasks.is_empty());
        assert!(s.check_task.is_none());
    }
}

#[test]
fn list_commands_combine_with_search_and_keep_repo_scope_after_reordering() {
    let (_home, mut s) = fixture(vec![
        fixture_path!("/z/中文 beta").into(),
        fixture_path!("/a/中文 alpha").into(),
        fixture_path!("/b/other").into(),
    ]);
    update(
        &mut s,
        clean(fixture_path!("/z/中文 beta")),
        "2026-10-23T00:00:00Z",
        1,
    );
    s.paste("中文");
    s.focus(Some(fixture_path!("/z/中文 beta").into()));
    key(&mut s, KeyCode::Home);
    key(&mut s, KeyCode::Char('/'));
    s.paste("repos filter");
    key(&mut s, KeyCode::Enter);
    key(&mut s, KeyCode::Down);
    key(&mut s, KeyCode::Esc);
    key(&mut s, KeyCode::Esc);
    assert_eq!(s.query, "中文");
    assert_eq!(s.bar.editor().text, "中文");
    assert_eq!(s.filter, Filter::All);
    assert_eq!(
        s.selected_path(),
        Some(fixture_path!("/z/中文 beta").into())
    );
    key(&mut s, KeyCode::Home);
    key(&mut s, KeyCode::Char('/'));
    s.paste("repos sort name");
    key(&mut s, KeyCode::Enter);
    assert_eq!(s.query, "中文");
    assert_eq!(s.bar.editor().text, "中文");
    assert_eq!(
        s.selected_path(),
        Some(fixture_path!("/z/中文 beta").into())
    );
    key(&mut s, KeyCode::Home);
    key(&mut s, KeyCode::Char('/'));
    s.paste("repos filter clean");
    key(&mut s, KeyCode::Enter);
    assert_eq!(s.query, "中文");
    assert_eq!(s.bar.editor().text, "中文");
    assert_eq!(paths(&s), [PathBuf::from(fixture_path!("/z/中文 beta"))]);
    key(&mut s, KeyCode::Home);
    key(&mut s, KeyCode::Char('/'));
    s.paste("repos filter unchecked");
    key(&mut s, KeyCode::Enter);
    assert_eq!(paths(&s), [PathBuf::from(fixture_path!("/a/中文 alpha"))]);
    command(&mut s, "repos remove");
    assert!(
        matches!(&s.mode, Mode::Confirm { operation: Confirmation::Remove { path, .. }, .. } if path == Path::new(fixture_path!("/a/中文 alpha")))
    );
}

#[test]
fn list_menus_support_mouse_and_do_not_take_over_other_views() {
    use crossterm::event::{MouseButton, MouseEvent, MouseEventKind};
    let (_home, mut s) = fixture(vec![fixture_path!("/example/a").into()]);
    command(&mut s, "repos filter");
    render(&mut s, 140, 30);
    let (area, _) = s
        .command_items
        .iter()
        .find(|(_, index)| {
            matches!(&s.bar, bar::InputBar::Command { menu: command::completion::Menu::Options(values), .. } if values.options[*index].value.action() == Action::Filter(Filter::Unchecked))
        })
        .copied()
        .unwrap();
    s.mouse(
        MouseEvent {
            kind: MouseEventKind::Down(MouseButton::Left),
            column: area.x,
            row: area.y,
            modifiers: KeyModifiers::NONE,
        },
        &Cancel::default(),
    )
    .unwrap();
    assert_eq!(s.filter, Filter::Unchecked);
    command(&mut s, "help");
    command(&mut s, "repos sort name");
    assert_eq!(s.page, Page::Help);
    assert_eq!(s.order, Order::Priority);
    assert_eq!(s.message, i18n::tr!(RepositoryListOnly));
}

#[cfg(feature = "developer-scheduler")]
#[test]
fn repositories_without_remotes_remain_normal_after_scheduled_and_manual_fetch() {
    let _language = i18n::using(i18n::Language::Chinese);
    let f = support::Fixture::create();
    support::git(&f.repo, &["remote", "remove", "origin"]);
    let (_home, mut s) = fixture(vec![f.repo.clone()]);
    s.service.run_scheduled(&Cancel::default(), |_| {}).unwrap();
    s.reload(&Cancel::default()).unwrap();
    let text = render(&mut s, 100, 28);
    assert!(text.contains("正常 1 · 需关注 0 · 失败 0"), "{text}");
    assert!(
        text.lines()
            .any(|line| line.contains("✓ repo") && line.contains("—")),
        "{text}"
    );
    s.filter_repositories(Filter::Problems);
    assert!(s.rows().is_empty());
    s.filter_repositories(Filter::Clean);
    assert_eq!(s.rows().len(), 1);
    command(&mut s, "repo fetch");
    wait(&mut s);
    assert_eq!(s.message, i18n::tr!(NoRemoteConfiguredSkipped));
    assert!(render(&mut s, 100, 28).contains("✓ repo"));
    assert!(s.repository_errors.is_empty());
    let records = s.service.store.tasks(10).unwrap();
    assert!(records.iter().all(|record| !record.pending()));
    let manual = records
        .iter()
        .find(|record| matches!(record.spec.retry, engine::tasks::Retry::Fetch { .. }))
        .unwrap();
    assert!(matches!(&manual.state,
        engine::tasks::State::Finished { outcome: engine::tasks::Outcome::Succeeded { detail }, .. }
        if detail.contains(i18n::tr!(NoRemoteConfiguredSkipped))
    ));
    s.shutdown();
}

#[test]
fn home_uses_the_checked_out_branch_and_the_branch_view_keeps_other_branch_differences() {
    let _language = i18n::using(i18n::Language::Chinese);
    let f = support::Fixture::create();
    support::git(
        &f.repo,
        &["checkout", "-b", "feature", "--track", "origin/main"],
    );
    for message in ["one", "two", "three"] {
        support::git(&f.repo, &["commit", "--allow-empty", "-m", message]);
    }
    support::git(&f.repo, &["checkout", "main"]);
    let (_home, mut s) = fixture(vec![f.repo.clone()]);
    s.service.run(&Cancel::default(), |_| {}).unwrap();
    s.reload(&Cancel::default()).unwrap();
    let home = render(&mut s, 100, 28);
    assert!(
        home.lines()
            .any(|line| line.contains("✓ repo") && line.contains("↑0 ↓0")),
        "{home}"
    );
    let wide_home = render(&mut s, 180, 32);
    assert!(wide_home.contains("同步：↑0 ↓0"), "{wide_home}");
    assert!(wide_home.contains("分支：main"), "{wide_home}");
    assert!(
        !wide_home.contains("feature") && !wide_home.contains("分支同步：feature"),
        "{wide_home}"
    );
    command(&mut s, "repo branch");
    wait(&mut s);
    let branches = render(&mut s, 100, 28);
    assert!(
        branches
            .lines()
            .any(|line| line.contains("feature") && line.contains("↑3 ↓0")),
        "{branches}"
    );
    assert!(
        branches
            .lines()
            .any(|line| line.contains("* main") && line.contains("↑0 ↓0")),
        "{branches}"
    );
    command(&mut s, "repos");
    command(&mut s, "repo branch switch feature");
    wait(&mut s);
    assert!(matches!(
        s.mode,
        Mode::Confirm {
            operation: Confirmation::Mutation { .. },
            ..
        }
    ));
    key(&mut s, KeyCode::Enter);
    wait(&mut s);
    command(&mut s, "repos");
    let switched = render(&mut s, 100, 28);
    assert!(
        switched
            .lines()
            .any(|line| line.contains("! repo") && line.contains("↑3 ↓0")),
        "{switched}"
    );
    assert!(render(&mut s, 180, 32).contains("分支：feature"));
    s.shutdown();
}

#[cfg(feature = "developer-scheduler")]
#[test]
fn home_branch_is_in_selected_details_and_the_list_keeps_its_existing_columns() {
    let f = support::Fixture::create();
    support::git(&f.repo, &["remote", "remove", "origin"]);
    let (_home, mut s) = fixture(vec![f.repo.clone()]);
    s.service.run_scheduled(&Cancel::default(), |_| {}).unwrap();
    s.reload(&Cancel::default()).unwrap();
    for language in [i18n::Language::Chinese, i18n::Language::English] {
        let _language = i18n::using(language);
        let branch = i18n::tf!(FieldLabel, label = i18n::tr!(Branch));
        for width in [120, 160, 200] {
            let text = render(&mut s, width, 30);
            assert!(text.contains(&format!("{branch}main")), "{width}\n{text}");
            let header = text
                .lines()
                .find(|line| {
                    line.contains(i18n::tr!(Worktree)) && line.contains(i18n::tr!(SyncColumn))
                })
                .unwrap();
            assert!(!header.contains(i18n::tr!(Branch)), "{header}");
        }
        for width in [60, 90, 100] {
            let text = render(&mut s, width, 30);
            assert!(!text.contains(&format!("{branch}main")), "{width}\n{text}");
            assert!(
                text.lines()
                    .any(|line| line.contains("✓ repo") && !line.contains("main")),
                "{width}\n{text}"
            );
        }
    }
    support::git(&f.repo, &["checkout", "--detach"]);
    s.service
        .check_repository(&f.repo, &Cancel::default(), |_| {})
        .unwrap();
    s.reload(&Cancel::default()).unwrap();
    for language in [i18n::Language::Chinese, i18n::Language::English] {
        let _language = i18n::using(language);
        let expected = format!(
            "{}{}",
            i18n::tf!(FieldLabel, label = i18n::tr!(Branch)),
            i18n::tr!(OverviewDetached)
        );
        assert!(render(&mut s, 160, 30).contains(&expected));
    }
    s.shutdown();
}

#[test]
fn home_attention_uses_current_branch_commits_and_actual_failures_take_priority() {
    let _language = i18n::using(i18n::Language::Chinese);
    let f = support::Fixture::create();
    support::git(&f.repo, &["branch", "experiment"]);
    support::git(
        &f.repo,
        &["branch", "--set-upstream-to=origin/main", "experiment"],
    );
    support::git(&f.repo, &["commit", "--allow-empty", "-m", "ahead"]);
    support::git(&f.repo, &["commit", "--allow-empty", "-m", "ahead two"]);
    support::git(&f.repo, &["commit", "--allow-empty", "-m", "ahead three"]);
    support::git(&f.repo, &["branch", "--force", "experiment", "main"]);
    support::write(f.repo.join("untracked"), "keep\n");
    let (_home, mut s) = fixture(vec![f.repo.clone()]);
    s.service.run(&Cancel::default(), |_| {}).unwrap();
    s.reload(&Cancel::default()).unwrap();
    for (width, height) in [(60, 18), (100, 28), (180, 36)] {
        let text = render(&mut s, width, height);
        assert!(text.contains("正常 0 · 需关注 1 · 失败 0"), "{text}");
        assert!(
            text.lines()
                .any(|line| line.contains("! repo") && line.contains("↑3 ↓0")),
            "{text}"
        );
        assert!(
            !text.contains("已同步") && !text.contains("待同步"),
            "{text}"
        );
    }
    s.filter_repositories(Filter::Problems);
    assert_eq!(s.rows().len(), 1);
    s.filter_repositories(Filter::Clean);
    assert!(s.rows().is_empty());
    s.repository_errors
        .insert(f.repo.clone(), "actual operation failure".into());
    s.filter_repositories(Filter::Problems);
    assert_eq!(s.rows().len(), 1);
    assert!(render(&mut s, 100, 28).contains("× repo"));
    s.service.run(&Cancel::default(), |_| {}).unwrap();
    s.reload(&Cancel::default()).unwrap();
    assert!(render(&mut s, 100, 28).contains("! repo"));
    s.filter_repositories(Filter::Failed);
    assert!(s.rows().is_empty());
}

#[test]
fn home_colors_distinguish_unknown_data_and_failed_checks_from_independent_operation_errors() {
    use engine::domain::synchronization::{Checkout, Synchronization};
    use ratatui::style::Color;
    fn colors(screen: &mut Screen, symbol: &str, expected: (Color, Color, Color)) {
        let mut terminal = Terminal::new(TestBackend::new(100, 28)).unwrap();
        terminal.draw(|frame| view::render(frame, screen)).unwrap();
        let buffer = terminal.backend().buffer();
        let point = (0..28)
            .flat_map(|y| (0..100).map(move |x| (x, y)))
            .find(|point| buffer[*point].symbol() == symbol)
            .unwrap();
        let workspace = (0..100)
            .find(|x| buffer[(*x, point.1 - 1)].symbol() == "工")
            .unwrap();
        let sync = (0..100)
            .find(|x| buffer[(*x, point.1 - 1)].symbol() == "同")
            .unwrap();
        assert_eq!(buffer[point].fg, expected.0);
        assert_eq!(buffer[(workspace, point.1)].fg, expected.1);
        assert_eq!(buffer[(sync, point.1)].fg, expected.2);
        assert_eq!(buffer[(point.0 + 2, point.1)].fg, Color::Reset);
    }
    let _language = i18n::using(i18n::Language::Chinese);
    let path = fixture_path!("/example/repo");
    let (_home, mut s) = fixture(vec![path.into()]);
    update(&mut s, clean(path), "2026-10-28T04:00:00Z", 1);
    colors(
        &mut s,
        "✓",
        (Color::LightGreen, Color::DarkGray, Color::DarkGray),
    );
    update(&mut s, failed(path), "2026-10-28T04:01:00Z", 2);
    colors(
        &mut s,
        "×",
        (Color::LightRed, Color::LightRed, Color::LightRed),
    );
    let mut known = clean(path);
    let RepositoryResult::Clean {
        synchronization, ..
    } = &mut known
    else {
        unreachable!()
    };
    *synchronization = Synchronization::Current {
        remote_branches: None,
        checkout: Checkout::Compared {
            branch: "main".into(),
            ahead: 0,
            behind: 0,
        },
    };
    update(&mut s, known, "2026-10-28T04:02:00Z", 3);
    s.repository_errors
        .insert(path.into(), "a separate write failed".into());
    colors(
        &mut s,
        "×",
        (Color::LightRed, Color::DarkGray, Color::LightGreen),
    );
    s.repository_errors.clear();
    let mut modified = attention(path);
    let RepositoryResult::Attention {
        synchronization, ..
    } = &mut modified
    else {
        unreachable!()
    };
    *synchronization = Synchronization::Current {
        remote_branches: None,
        checkout: Checkout::Compared {
            branch: "main".into(),
            ahead: 3,
            behind: 1,
        },
    };
    update(&mut s, modified.clone(), "2026-10-28T04:03:00Z", 4);
    colors(&mut s, "!", (Color::Yellow, Color::Yellow, Color::Yellow));
    let RepositoryResult::Attention { issues, pushes, .. } = &mut modified else {
        unreachable!()
    };
    *issues = Issues::new(
        Issue {
            kind: IssueKind::Dirty,
            detail: "modified".into(),
        },
        vec![Issue {
            kind: IssueKind::PushFailed,
            detail: "rejected".into(),
        }],
    );
    let target = |branch: &str| PushTarget {
        branch: branch.into(),
        local_ref: format!("refs/heads/{branch}"),
        local_oid: "a".repeat(40),
        remote: "origin".into(),
        remote_ref: format!("refs/heads/{branch}"),
        remote_oid: engine::domain::RemoteTip::Existing("b".repeat(40)),
        ahead_commits: 1,
    };
    pushes.extend([
        Publication::Pushed {
            target: target("main"),
        },
        Publication::Failed {
            target: target("feature"),
            phase: engine::domain::Phase::Transfer,
            error: "rejected".into(),
        },
    ]);
    update(&mut s, modified, "2026-10-28T04:04:00Z", 5);
    colors(&mut s, "×", (Color::LightRed, Color::Yellow, Color::Yellow));
    let text = render(&mut s, 100, 28);
    assert!(
        text.contains("正常 0 · 需关注 0 · 失败 1") && !text.contains("部分失败"),
        "{text}"
    );
    for filter in [Filter::Failed, Filter::Problems] {
        s.filter_repositories(filter);
        assert_eq!(s.rows().len(), 1);
    }
}

#[test]
fn repository_marks_use_paths_across_filtering_and_drive_the_review() {
    let _language = i18n::using(i18n::Language::English);
    let alpha = PathBuf::from(fixture_path!("/repos/alpha"));
    let beta = PathBuf::from(fixture_path!("/repos/beta"));
    let gamma = PathBuf::from(fixture_path!("/repos/gamma"));
    let (_home, mut s) = fixture(vec![alpha.clone(), beta.clone(), gamma.clone()]);
    assert!(!render(&mut s, 132, 32).contains("[ ]"));
    command(&mut s, "select");
    assert!(s.repository_marks.marks().unwrap().contains(&alpha));
    key(&mut s, KeyCode::Down);
    key(&mut s, KeyCode::Char(' '));
    assert_eq!(s.repository_marks.marks().unwrap().len(), 2);

    s.paste("gamma");
    s.key(
        KeyEvent::new(KeyCode::Char('a'), KeyModifiers::CONTROL),
        &Cancel::default(),
    )
    .unwrap();
    assert_eq!(s.repository_marks.marks().unwrap().len(), 3);
    s.key(
        KeyEvent::new(KeyCode::Char('a'), KeyModifiers::CONTROL),
        &Cancel::default(),
    )
    .unwrap();
    assert_eq!(s.repository_marks.marks().unwrap().len(), 2);
    assert_eq!(s.selected_path(), Some(gamma.clone()));
    command(&mut s, "repos sort path");
    key(&mut s, KeyCode::Enter);
    let actions = render(&mut s, 132, 32);
    assert!(
        actions.contains(i18n::tr!(RepositoryBatchFetch)),
        "{actions}"
    );
    for label in [
        i18n::tr!(RepositoryBatchPull),
        i18n::tr!(RepositoryBatchPush),
        i18n::tr!(RepositoryBatchSync),
        i18n::tr!(RepositoryBatchRemove),
    ] {
        assert!(actions.contains(label), "{actions}");
    }
    for _ in 0..4 {
        key(&mut s, KeyCode::Down);
    }
    key(&mut s, KeyCode::Enter);
    assert!(matches!(
        &s.mode, Mode::Confirm { operation: Confirmation::RemoveRepositories { paths, .. }, .. }
            if paths == &[alpha, beta]
    ));
    let preview = render(&mut s, 132, 32);
    assert!(preview.contains(i18n::tr!(RepositoryBatchRemoveReview)));
    assert!(preview.contains("alpha") && preview.contains("beta"));
    assert!(!preview.contains("gamma"));
    key(&mut s, KeyCode::Esc);
    assert_eq!(s.repository_marks.marks().unwrap().len(), 2);
    key(&mut s, KeyCode::Esc);
    key(&mut s, KeyCode::Esc);
    assert!(!s.repository_marks.active());
    s.shutdown();
}

#[test]
fn fetch_selected_updates_only_marked_repositories_and_keeps_the_complete_report() {
    let first = support::Fixture::create();
    let second = support::Fixture::create();
    let third = support::Fixture::create();
    let (_home, mut s) = fixture(vec![
        first.repo.clone(),
        second.repo.clone(),
        third.repo.clone(),
    ]);
    let cancel = Cancel::default();
    let complete = s.service.run(&cancel, |_| {}).unwrap();
    let original = s.service.store.repository_reports().unwrap();
    s.reload(&cancel).unwrap();
    command(&mut s, "select clear");
    command(&mut s, "repos fetch");
    assert!(s.check_task.is_none());
    while !s.bar.is_plain() {
        key(&mut s, KeyCode::Esc);
    }
    s.focus(Some(first.repo.clone()));
    key(&mut s, KeyCode::Insert);
    s.focus(Some(second.repo.clone()));
    key(&mut s, KeyCode::Char(' '));
    s.focus(Some(third.repo.clone()));
    assert_eq!(
        s.repository_marks.marks().unwrap(),
        &[first.repo.clone(), second.repo.clone()]
            .into_iter()
            .collect()
    );
    command(&mut s, "repos fetch");
    assert!(s.check_task.is_some(), "{}", s.message);
    let started = Instant::now();
    while s.check_task.is_some() {
        s.poll_check();
        assert!(started.elapsed() < WORKER_TIMEOUT);
        thread::sleep(Duration::from_millis(5));
    }
    assert!(!s.message.is_error(), "{}", s.message);
    let reports = s.service.store.repository_reports().unwrap();
    for path in [&first.repo, &second.repo] {
        assert!(
            reports[path].repository_revisions[path] > original[path].repository_revisions[path]
        );
    }
    assert_eq!(
        reports[&third.repo].repository_revisions,
        original[&third.repo].repository_revisions
    );
    let service::CachedReport::Available { report, .. } = &s.snapshot.report else {
        panic!("complete report");
    };
    assert_eq!(report.repository_revisions, complete.repository_revisions);
    s.reload(&cancel).unwrap();
    let service::CachedReport::Available { report, .. } = &s.snapshot.report else {
        panic!("persisted complete report");
    };
    assert_eq!(report.repository_revisions, complete.repository_revisions);

    command(&mut s, "repos selected remove");
    assert!(matches!(
        &s.mode,
        Mode::Confirm {
            operation: Confirmation::RemoveRepositories { .. },
            ..
        }
    ));
    key(&mut s, KeyCode::Enter);
    wait(&mut s);
    assert_eq!(
        s.service.store.config().unwrap().repositories,
        [third.repo.clone()]
    );
    assert!(first.repo.join(".git").exists() && second.repo.join(".git").exists());
    assert!(s.repository_marks.marks().unwrap().is_empty());
    s.shutdown();
}

#[test]
fn selected_branch_operations_review_and_apply_only_their_own_targets() {
    let _language = i18n::using(i18n::Language::English);
    let local = |fixture: &support::Fixture| support::git(&fixture.repo, &["rev-parse", "HEAD"]);
    let remote = |fixture: &support::Fixture| support::git(&fixture.remote, &["rev-parse", "main"]);
    for (operation, pulls, pushes) in [
        ("pull", true, false),
        ("push", false, true),
        ("sync", true, true),
    ] {
        let incoming = support::Fixture::create();
        incoming.advance();
        let outgoing = support::Fixture::create();
        outgoing.commit("outgoing", "outgoing");
        let diverged = support::Fixture::create();
        diverged.commit("diverged", "diverged");
        diverged.advance();
        let untouched = support::Fixture::create();
        untouched.commit("untouched", "untouched");
        let before = [
            local(&incoming),
            remote(&outgoing),
            local(&diverged),
            remote(&diverged),
            remote(&untouched),
        ];
        let (_home, mut s) = fixture(
            [&incoming, &outgoing, &diverged, &untouched]
                .into_iter()
                .map(|f| f.repo.clone())
                .collect(),
        );
        for fixture in [&incoming, &outgoing, &diverged] {
            s.focus(Some(fixture.repo.clone()));
            command(&mut s, "select");
        }
        s.focus(Some(untouched.repo.clone()));
        let batch = format!("repos selected {operation}");
        command(&mut s, &batch);
        wait(&mut s);
        assert!(matches!(
            &s.mode,
            Mode::Confirm {
                operation: Confirmation::RepositoryBatch { .. },
                choice: crate::confirmation::Choice::Return,
            }
        ));
        let preview = render(&mut s, 180, 70);
        for fixture in [&incoming, &outgoing, &diverged] {
            assert!(
                preview.contains(&*fixture.repo.to_string_lossy()),
                "{preview}"
            );
        }
        assert!(!preview.contains(&*untouched.repo.to_string_lossy()));
        assert!(preview.contains("origin/main"));
        assert!(preview.contains(i18n::tr!(RepositoryBatchBlocked)));
        assert_eq!(local(&incoming), before[0]);
        assert_eq!(remote(&outgoing), before[1]);
        key(&mut s, KeyCode::Enter);
        assert!(s.repository_list_active());
        assert_eq!(local(&incoming), before[0]);
        assert_eq!(remote(&outgoing), before[1]);

        command(&mut s, &batch);
        wait(&mut s);
        key(&mut s, KeyCode::Left);
        key(&mut s, KeyCode::Enter);
        wait(&mut s);
        assert_eq!(
            local(&incoming),
            if pulls {
                remote(&incoming)
            } else {
                before[0].clone()
            }
        );
        assert_eq!(
            remote(&outgoing),
            if pushes {
                local(&outgoing)
            } else {
                before[1].clone()
            }
        );
        assert_eq!(local(&diverged), before[2]);
        assert_eq!(remote(&diverged), before[3]);
        assert_eq!(remote(&untouched), before[4]);

        let tasks = s.service.store.tasks(20).unwrap();
        let action = tasks
            .iter()
            .find(|task| {
                matches!(
                    &task.state,
                    engine::tasks::State::Finished {
                        outcome: engine::tasks::Outcome::Failed { .. },
                        ..
                    }
                )
            })
            .expect("result records blocked repositories");
        let engine::tasks::Scope::Repositories { paths } = &action.spec.scope else {
            panic!("batch should be journaled with selected repository paths")
        };
        assert_eq!(paths.len(), 3);
        assert!(!paths.contains(&untouched.repo));
        assert!(paths.contains(&diverged.repo));
        s.shutdown();
    }
}

#[test]
fn batch_push_shares_the_concurrency_limit_and_refreshes_each_finished_row() {
    let _language = i18n::using(i18n::Language::English);
    let mut repositories = std::array::from_fn::<_, 3, _>(|_| support::Fixture::create());
    repositories.sort_by(|left, right| left.repo.cmp(&right.repo));
    let [first, second, third] = &repositories;
    for repository in &repositories {
        repository.commit("outgoing", "outgoing");
        support::write(repository.repo.join("untracked"), "keep");
    }
    let (_home, mut s) = fixture(
        repositories
            .iter()
            .map(|repository| repository.repo.clone())
            .collect(),
    );
    s.config.max_concurrency = 2;
    s.service.store.save_config(&s.config).unwrap();
    let cancel = Cancel::default();
    s.service.run(&cancel, |_| {}).unwrap();
    s.reload(&cancel).unwrap();
    let initial = render(&mut s, 140, 34);
    assert_eq!(
        initial
            .lines()
            .filter(|line| line.contains("! repo") && line.contains("↑1 ↓0"))
            .count(),
        3,
        "{initial}"
    );

    let first_gate = gate_git(&mut s, first, GitOperation::Push);
    let second_gate = gate_git(&mut s, second, GitOperation::Push);
    let third_gate = gate_git(&mut s, third, GitOperation::Push);
    command(&mut s, "select all");
    command(&mut s, "repos selected push");
    wait(&mut s);
    assert!(matches!(
        &s.mode,
        Mode::Confirm {
            operation: Confirmation::RepositoryBatch { .. },
            ..
        }
    ));
    key(&mut s, KeyCode::Left);
    key(&mut s, KeyCode::Enter);
    poll_background_until(&mut s, |_| {
        first_gate.started.exists() && second_gate.started.exists()
    });
    s.poll(&cancel);
    let spinner = s.repository_spinner(&first.repo).expect("first push");
    assert_eq!(s.repository_spinner(&second.repo), Some(spinner));
    assert!(s.repository_spinner(&third.repo).is_none());
    assert!(!third_gate.started.exists());
    let running = format!("[✓] {spinner} repo");
    let frame = render(&mut s, 140, 34);
    assert_eq!(
        frame
            .lines()
            .filter(|line| line.contains(&running) && line.contains("↑1 ↓0"))
            .count(),
        2,
        "{frame}"
    );

    first_gate.release();
    poll_background_until(&mut s, |_| third_gate.started.exists());
    s.poll(&cancel);
    let spinner = s.repository_spinner(&second.repo).expect("second push");
    assert_eq!(s.repository_spinner(&third.repo), Some(spinner));
    assert!(s.repository_spinner(&first.repo).is_none());
    let frame = render(&mut s, 140, 34);
    assert!(
        frame
            .lines()
            .any(|line| line.contains("[✓] ! repo") && line.contains("↑0 ↓0")),
        "{frame}"
    );
    assert_eq!(
        s.result_for(&first.repo)
            .unwrap()
            .synchronization()
            .current_commits(),
        Some((0, 0))
    );
    assert_eq!(
        s.result_for(&second.repo)
            .unwrap()
            .synchronization()
            .current_commits(),
        Some((1, 0))
    );
    assert_eq!(
        s.result_for(&third.repo)
            .unwrap()
            .synchronization()
            .current_commits(),
        Some((1, 0))
    );

    second_gate.release();
    third_gate.release();
    wait(&mut s);
    assert!(s.repository_list_active());
    assert!(
        repositories
            .iter()
            .all(|repository| s.repository_spinner(&repository.repo).is_none())
    );
    let finished = render(&mut s, 140, 34);
    assert_eq!(
        finished
            .lines()
            .filter(|line| line.contains("[✓] ! repo") && line.contains("↑0 ↓0"))
            .count(),
        3,
        "{finished}"
    );
    s.shutdown();
}

#[test]
fn batch_preview_shares_the_concurrency_limit_and_can_cancel_queued_work() {
    let mut repositories = std::array::from_fn::<_, 3, _>(|_| support::Fixture::create());
    repositories.sort_by(|left, right| left.repo.cmp(&right.repo));
    let [first, second, third] = &repositories;
    let (_home, mut s) = fixture(
        repositories
            .iter()
            .map(|repository| repository.repo.clone())
            .collect(),
    );
    s.config.max_concurrency = 2;
    let first_gate = gate_git(&mut s, first, GitOperation::Fetch);
    let second_gate = gate_git(&mut s, second, GitOperation::Fetch);
    let third_gate = gate_git(&mut s, third, GitOperation::Fetch);
    command(&mut s, "select all");
    command(&mut s, "repos selected sync");
    poll_background_until(&mut s, |_| {
        first_gate.started.exists() && second_gate.started.exists()
    });
    assert!(!third_gate.started.exists());
    key(&mut s, KeyCode::Esc);
    wait(&mut s);
    assert!(matches!(&s.mode, Mode::Error { .. }));
    assert!(!third_gate.started.exists());
    s.shutdown();
}
