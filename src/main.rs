mod bootstrap;
mod doctor;
use std::{env, process::ExitCode};

const SKILL_HELP: &str = "factory skills evidence --project <dir> (--attempt <id> [--plan <id>] | --selection <sha256>)\npreview / select [--skill <role=id>]... before --\n(factory preview | factory select --approve <sha256>) swarm --max-calls 3 --slots <1|2> --allow <routes> --limit <routes> [--attempt <id>] --share-notes <route> --project <dir> (--preset <default|full> | --team <file>) --read <path> <goal> --read <path> <goal>\nfactory preview reflect --project <dir> --role <role> --skill <id> --case <case> --evidence <tsv> [--left <manifest> --right <manifest>]\n(factory preview | factory select --approve <sha256>) reflect --project <dir> --role <role> --skill <id> --case <case> --evidence <tsv> --max-calls 3 --slots 1 --allow <routes> --limit <routes> --share-proposal <review-route>";

fn main() -> ExitCode {
    let mut args = env::args_os().skip(1).collect::<Vec<_>>().into_iter();
    let usage = "factory doctor [--lang pt|en] [--github]\nfactory discover --project <dir>\nfactory align --project <dir> [--decisions <path> [--approve <review-sha256>]]\nfactory explain --project <dir> --run <id>\nfactory board --project <dir> [--run <id>] [--lang pt|en] [--watch]\nfactory agents list\nfactory roles list\nfactory skills list\nfactory teams show <default|full>\nfactory eligible <plan|qa|run> <role> <goal|paths|source|diff> --allow <routes> --limit <routes> [--worker <name>] [--model <id>] (--preset <name> | --team <path>)...\nfactory select --approve <selection-sha256> <preview-arguments>\nfactory preview <plan|qa|run> --lang pt|en --baseline full|default --max-calls <n> --allow <routes> --limit <routes> [--defaults] [--require-security] [--alignment <sha256>] [--model <role=id>]... [--recommend <role> <workload> --left <manifest> --right <manifest> --prefer cost|duration]... [--guidance <task> <approval-sha256> <plan> <current> <proposed>] [--issue-file <path>] [--attempt <id>] [--max-cost <amount>] -- <stage arguments>\nfactory recommend <planned|manual> --allow <routes> --limit <routes> [--require <role>]... [--require-security] [--independent-review] [--preset <name> | --team <path>]\nfactory recommend model <stage> <role> <rust|node> <workload> --allow <routes> --limit <routes> (--preset <name> | --team <path>) --left <manifest> --right <manifest> --prefer cost|duration|manual [--model <id>]\nfactory compare --project <dir> --baseline <selection-sha256> --candidate <selection-sha256>\nfactory guidance --plan <path> --left <current> --right <proposed> [--approve <review-sha256> | --decline <review-sha256>]\nfactory guidance --project <dir> --withdraw <approval-sha256>\nfactory compare --role engineer|qa|reviewer --left <manifest> --right <manifest> [--skill <id>]\nfactory compare --guidance <plan> --left <current-manifest> --right <proposed-manifest> [--track]\nfactory evaluate outcome --attempt <id>\nfactory evaluate process --attempt <id>\nfactory trial --case <id> --version 1 --role <role> --adapter <id> --max-calls 1 [--model <id> [--skill <id>]] [--keep-test | --guidance <plan> current|proposed] [--attempt <id> --approve <sha256>]\nfactory trial verify --attempt <id> --assertion <line> [--approve <sha256>]\nfactory replay --all\nfactory replay --case <id> --version <number>\nfactory plan --project <dir> --profile rust|node (--preset full | --team <path>) --issue <number>\nfactory qa --project <dir> (--preset full | --team <path>) --plan <id> --approve <plan-sha256>\nfactory run --project <dir> (--preset default|full | --team <path>) [--require-security] --plan <id> --approve <review-sha256>\nfactory run --project <dir> (--preset default|full | --team <path>) [--require-security] --accept <test> --file <src> [--file <src> ...] (\"<goal>\" | --issue <number>)\nfactory decide --project <dir> --run <id> --gate review --choice approve|decline|changes --confirm <sha256>\nfactory qa verify --project <dir> --plan <id> --approve <review-sha256> --case <path> --approve-case <case-sha256>\nfactory deliver --project <dir> --run <id> --approve <report-sha256> --commit --push --draft-pr\nfactory run --project . --agent <id> \"Implementa factory version\"";
    let invalid = || {
        eprintln!("{usage}\n{SKILL_HELP}\n{}", bootstrap::feedback::USAGE);
        ExitCode::from(2)
    };
    match args.next().as_deref().and_then(|a| a.to_str()) {
        Some("discover") => return bootstrap::discover(args.as_slice()),
        Some("board") => return bootstrap::board(args.as_slice()),
        Some("feedback") => return bootstrap::feedback::start(args.as_slice()),
        Some(cmd @ ("plan" | "qa")) => return bootstrap::plan(cmd, args.as_slice()),
        Some(cmd @ ("decide" | "deliver" | "guidance" | "align")) => {
            return bootstrap::approval(cmd, args.as_slice());
        }
        Some(
            cmd @ ("run" | "replay" | "trial" | "evaluate" | "compare" | "preview" | "select"),
        ) => {
            return bootstrap::start(cmd, args.collect());
        }
        Some("doctor") => {}
        command => {
            return info(command.unwrap_or_default(), args.as_slice(), usage)
                .unwrap_or_else(invalid);
        }
    }
    let Some((en, online)) = options(args) else {
        return invalid();
    };
    doctor::run(en, online);
    ExitCode::SUCCESS
}

fn info(command: &str, args: &[std::ffi::OsString], usage: &str) -> Option<ExitCode> {
    match (command, args) {
        ("skills", [action, rest @ ..]) if action == "evidence" => {
            return Some(bootstrap::skill_evidence::show(rest));
        }
        ("recommend", _) => return Some(bootstrap::recommend(args)),
        ("explain", _) => return Some(bootstrap::explain(args)),
        ("eligible", _) => return Some(bootstrap::eligible(args)),
        ("--help", _) => println!("{usage}\n{SKILL_HELP}\n{}", bootstrap::feedback::USAGE),
        (name, [action]) if action == "list" => return list(name),
        ("teams", [action, preset]) if action == "show" => {
            print!("{}", bootstrap::roles::template(preset.to_str()?)?)
        }
        _ => return None,
    }
    Some(ExitCode::SUCCESS)
}

fn list(name: &str) -> Option<ExitCode> {
    match name {
        "agents" => Some(bootstrap::agents()),
        "skills" => Some(bootstrap::skills::list()),
        "roles" => {
            print!("{}", bootstrap::roles::list());
            Some(ExitCode::SUCCESS)
        }
        _ => None,
    }
}

fn options(mut args: impl Iterator<Item = std::ffi::OsString>) -> Option<(bool, bool)> {
    let mut en = false;
    let mut online = false;
    while let Some(arg) = args.next() {
        match arg.to_str() {
            Some("--github") => online = true,
            Some("--lang") => match args.next().as_deref().and_then(|a| a.to_str()) {
                Some("en") => en = true,
                Some("pt") => en = false,
                _ => return None,
            },
            _ => return None,
        }
    }
    Some((en, online))
}
