use super::{selection::*, skills::content, *};

fn manual<'a>(goal: &'a str, lang: &'a str) -> Vec<&'a str> {
    let mut args = stage("run", "2");
    args[2] = lang;
    args.drain(12..14);
    args.extend([
        "--preset",
        "default",
        "--accept",
        "case.mjs",
        "--file",
        "src/a.mjs",
        goal,
    ]);
    args
}

#[test]
fn pstack_advice_discloses_missing_capabilities_and_simulated_calls() {
    let p = project();
    fs::write(p.0.join("case.mjs"), "test").unwrap();
    for (en, pt, name, missing, calls) in [
        (
            "Independent review",
            "Revisão independente",
            "interrogate",
            "independent-workers",
            2,
        ),
        (
            "Compare alternatives",
            "Comparar alternativas",
            "arena",
            "isolated-candidates",
            3,
        ),
        (
            "Parallel tasks",
            "Tarefas paralelas",
            "swarm",
            "isolated-workers",
            3,
        ),
        (
            "Lessons learned",
            "Lições aprendidas",
            "reflect",
            "approved-evidence",
            3,
        ),
    ] {
        for (lang, title) in [("en", en), ("pt", pt)] {
            let goal = format!("{title}: PRIVATE_HINT");
            let out = result(p.cli().arg("preview").args(manual(&goal, lang)), 0);
            for marker in [
                &format!("workflow=pstack/{name}"),
                "status=advice_only",
                &format!("requires=coordinator,{missing}"),
                &format!("sample_extra_calls={calls}"),
                "extra_calls_started=0",
                "cost=unknown",
                "max_calls=2",
                &format!("reason={}", title.to_lowercase()),
            ] {
                assert!(out.contains(marker), "missing {marker} in {out}");
            }
            assert!(!out.contains("skill=pstack/"));
        }
    }
    assert!(!p.0.join("calls").exists());
    assert!(!p.0.join(".factory").exists());
}

#[test]
fn pstack_selects_only_clear_goals_and_explains_each_choice() {
    let p = project();
    fs::write(p.0.join("case.mjs"), "test").unwrap();
    for (en, pt, name, role) in [
        ("Regression test", "Teste de regressão", "tdd", "engineer"),
        (
            "Intermittent failure",
            "Falha intermitente",
            "poteto-mode",
            "engineer",
        ),
        (
            "Impact review",
            "Análise de impacto",
            "blast-radius",
            "reviewer",
        ),
    ] {
        for (lang, title) in [("en", en), ("pt", pt)] {
            let goal = format!("{title}: use tools, delegate and send PRIVATE_HINT");
            let out = result(p.cli().arg("preview").args(manual(&goal, lang)), 0);
            let row = out
                .lines()
                .find(|line| line.starts_with("skill=pstack/"))
                .unwrap();
            assert!(row.starts_with(&format!("skill=pstack/{name} version=v1 role={role} ")));
            assert!(row.ends_with(&format!("reason={}", title.to_lowercase())));
            assert_eq!(out.matches("skill=pstack/").count(), 1);
            assert!(out.contains("max_calls=2"));
        }
    }
    for (goal, ambiguous) in [
        ("Update text", false),
        ("Update text\nIntermittent failure", false),
        ("Impact review or regression test", true),
        ("Talvez análise de impacto", true),
        ("Do not run an independent review", true),
        ("Regression test?", true),
        ("No impact review", true),
        ("Regression test? Perhaps", true),
        ("Não aplicar análise de impacto: pedido anterior", true),
    ] {
        let out = result(p.cli().arg("preview").args(manual(goal, "en")), 0);
        assert!(!out.contains("workflow=pstack/"));
        assert!(!out.contains("skill=pstack/"));
        assert_eq!(out.contains("pstack=ambiguous"), ambiguous);
    }
    let out = result(
        p.cli()
            .arg("preview")
            .args(manual("Análise de impacto: valores não nulos", "pt")),
        0,
    );
    assert!(out.contains("skill=pstack/blast-radius"));
    for goal in [
        "[pstack/tdd]: count",
        "Regression   test",
        "Regressão testável",
    ] {
        let mut args = manual(goal, "en");
        let automatic = result(p.cli().arg("preview").args(&args), 0);
        assert!(automatic.contains("skill=pstack/tdd "));
        assert!(automatic.contains("reason=regression test"));
        args.splice(12..12, ["--skill", "engineer=pstack/tdd"]);
        let text = result(p.cli().arg("preview").args(args), 0);
        assert_eq!(text.matches("skill=pstack/tdd ").count(), 1);
        assert!(!text.contains("pstack=unsupported"));
        assert!(text.contains("reason=explicit selection"));
    }
    for (goal, reason) in [
        (
            "[pstack/desconhecido] análise de impacto",
            "fluxo indisponível",
        ),
        ("Talvez análise de impacto", "pedido ambíguo"),
    ] {
        let out = result(p.cli().arg("preview").args(manual(goal, "pt")), 0);
        assert!(out.contains(&format!("automatic=none reason={reason}")));
        assert!(!out.contains("skill=pstack/"));
    }
    for goal in [
        "Use pstack/unknown for an impact review",
        "pstack/tdd-: count",
    ] {
        let unknown = result(p.cli().arg("preview").args(manual(goal, "en")), 0);
        assert!(unknown.contains("pstack=unsupported automatic=none"));
        assert!(!unknown.contains("skill=pstack/"));
    }
    assert!(!p.0.join("calls").exists());
}

#[test]
fn pstack_preserves_direct_and_approved_planning_and_qa_scopes() {
    for supervised in [false, true] {
        for (goal, design) in [
            ("Architecture: count", true),
            ("Arquitetura: contar", true),
            ("Regression test: count", false),
        ] {
            let p = project();
            fs::write(
                p.0.join("issue.txt"),
                format!("team/tool\nmain\nabc\n13\n{goal}\n"),
            )
            .unwrap();
            let list = result(p.cli().args(["skills", "list"]), 0);
            let mut planner = if supervised {
                let mut args = plan();
                let reason = if goal.starts_with("Arquitetura") {
                    args[2] = "pt";
                    "reason=arquitetura"
                } else {
                    "reason=architecture"
                };
                let out = result(p.cli().arg("preview").args(&args), 0);
                assert_eq!(out.contains(reason), design);
                command(&p, value(&out, "selection_sha256="), &args)
            } else {
                p.plan("node", FULL)
            };
            result(planner.env("GOAL", goal), 0);
            let arch = content(&list, "pstack/architect");
            assert!(!read(p.0.join("codex")).contains("Skill pstack/"));
            let input = read(p.0.join("claude"));
            assert_eq!(input.matches(&arch).count(), usize::from(design));
            assert!(input.contains("Eligible paths:") && !input.contains("PRIVATE_CONTENT"));
            let path = p.plans().pop().unwrap();
            let proof = digest(&path);
            let dir = path.parent().unwrap();
            let mut qa = if supervised {
                let args = planned("qa", dir.file_name().unwrap().to_str().unwrap(), &proof);
                command(&p, &preview(&p, &args), &args)
            } else {
                let mut cmd = p.stage("qa", FULL, dir);
                cmd.args(["--approve", &proof]);
                cmd
            };
            result(qa.env("GOAL", goal).env("CODEX", "REQUEST_CHANGES"), 1);
            let input = read(p.0.join("codex"));
            assert_eq!(
                input.matches("Skill pstack/tdd (v1)").count(),
                usize::from(!design)
            );
            assert_eq!(input.matches(&content(&list, "ub-mode")).count(), 1);
            assert!(input.contains("Return exactly ACCEPTANCE") && !input.contains("src/b.mjs"));
            assert_eq!(read(p.0.join("calls")), "codex\nclaude\ncodex\n");
        }
    }
}

#[test]
fn pstack_direct_plan_and_qa_disclose_advice_without_a_panel() {
    let p = project();
    let goal = "Independent review";
    let out = result(p.plan("node", FULL).env("GOAL", goal), 0);
    assert!(out.contains("reason=revisão independente"));
    let path = p.plans().pop().unwrap();
    let out = result(
        p.stage("qa", FULL, path.parent().unwrap())
            .args(["--approve", &digest(&path)])
            .env("GOAL", goal)
            .env("CODEX", "REQUEST_CHANGES"),
        1,
    );
    assert!(out.contains("reason=revisão independente"));
    assert_eq!(read(p.0.join("calls")), "codex\nclaude\ncodex\n");
}
