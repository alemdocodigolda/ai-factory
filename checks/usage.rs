include!("../tests/planning.rs");
#[test]
fn same_engineering_proposal_and_review_with_both_transports() {
    fn run(structured: bool) -> (String, String) {
        let p = Project::new();
        let node = std::env::split_paths(&std::env::var_os("PATH").unwrap())
            .map(|path| path.join("node"))
            .find(|path| path.is_file())
            .unwrap();
        std::os::unix::fs::symlink(node, p.0.join("bin/node")).unwrap();
        fs::write(p.0.join("package.json"), "{}\n").unwrap();
        fs::write(p.0.join("src/a.mjs"), "export const value = 0;\n").unwrap();
        fs::write(
            p.0.join("tests/suite.test.mjs"),
            "import test from 'node:test'; test('one',()=>{});\n",
        )
        .unwrap();
        fs::write(p.0.join("check.mjs"),"import test from 'node:test'; import assert from 'node:assert/strict'; import {value} from '../src/a.mjs'; test('check',()=>assert.equal(value,1));\n").unwrap();
        let mut cmd = p.cli();
        cmd.args([
            "run",
            "--project",
            ".",
            "--preset",
            "default",
            "--accept",
            "check.mjs",
            "--file",
            "src/a.mjs",
            "Make value one",
        ]);
        if structured {
            cmd.env("FACTORY_USAGE","structured").env("CODEX",r#"{"type":"turn.started"}
{"type":"item.completed","item":{"type":"agent_message","text":"EDIT src/a.mjs\nexport const value = 0;\nWITH\nexport const value = 1;\nEND EDIT"}}
{"type":"turn.completed","usage":{"input_tokens":12,"cached_input_tokens":9,"output_tokens":4}}"#)
                .env("CLAUDE",r#"{"type":"result","subtype":"success","is_error":false,"result":"APPROVE","usage":{"input_tokens":0,"output_tokens":3},"modelUsage":{"claude-sonnet-4-6":{"outputTokens":3}}}"#);
        } else {
            cmd.env("FACTORY_USAGE", "text")
                .env("CODEX", "EDIT src/a.mjs\nexport const value = 0;\nWITH\nexport const value = 1;\nEND EDIT")
                .env("CLAUDE", "APPROVE");
        }
        let out = cmd.output().unwrap();
        assert!(out.status.success(), "{out:?}");
        assert_eq!(read(p.0.join("calls")), "codex\nclaude\n");
        assert_eq!(read(p.0.join("src/a.mjs")), "export const value = 0;\n");
        let dir = p.only_attempt();
        let id = dir.file_name().unwrap().to_str().unwrap();
        let usage = read(dir.join(format!("usage-{id}.tsv")));
        assert!(usage.starts_with(&format!("v1\trun\t{id}\t-\n")));
        if structured {
            assert!(usage.ends_with("worker\tengineer\tcodex\tOpenAI\t-\t12\t4\t9\t-\t-\t-\nworker\treviewer\tclaude\tAnthropic\tclaude-sonnet-4-6\t0\t3\t-\t-\t-\t-\n"));
        } else {
            assert!(
                usage
                    .lines()
                    .skip(1)
                    .all(|s| s.ends_with("\t-\t-\t-\t-\t-\t-\t-"))
            );
        }
        let report = read(dir.join("report.txt"));
        assert!(report.contains("review=approved\n"));
        assert!(report.ends_with("state=review_required\n"));
        (
            report
                .lines()
                .filter(|s| {
                    !s.starts_with("elapsed_ms=") && !s.starts_with("proposal_ready_utc_ms=")
                })
                .collect::<Vec<_>>()
                .join("\n"),
            read(dir.join("change.patch")),
        )
    }
    assert_eq!(run(false), run(true));
}
