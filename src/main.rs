mod bootstrap;
mod doctor;
use std::{env, process::ExitCode};

fn main() -> ExitCode {
    let mut args = env::args_os().skip(1).collect::<Vec<_>>().into_iter();
    let usage = "factory doctor [--lang pt|en] [--github]\nfactory board --project <dir> [--run <id>] [--lang pt|en] [--watch]\nfactory agents list\nfactory roles list\nfactory teams show <default|full>\nfactory plan --project <dir> --profile rust|node (--preset full | --team <path>) --issue <number>\nfactory qa --project <dir> (--preset full | --team <path>) --plan <id> --approve <plan-sha256>\nfactory run --project <dir> (--preset default|full | --team <path>) --plan <id> --approve <review-sha256>\nfactory run --project <dir> (--preset default|full | --team <path>) --accept <test> --file <src> [--file <src> ...] (\"<goal>\" | --issue <number>)\nfactory decide --project <dir> --run <id> --gate review --choice approve|decline|changes --confirm <sha256>\nfactory deliver --project <dir> --run <id> --approve <report-sha256> --commit --push --draft-pr\nfactory run --project . --agent <id> \"Implementa factory version\"";
    let invalid = || {
        eprintln!("{usage}\n{}", bootstrap::feedback::USAGE);
        ExitCode::from(2)
    };
    match args.next().as_deref().and_then(|a| a.to_str()) {
        Some("board") => return bootstrap::board(args.as_slice()),
        Some("feedback") => return bootstrap::feedback::start(args.as_slice()),
        Some("agents") if args.as_slice() == [std::ffi::OsString::from("list")] => {
            return bootstrap::agents();
        }
        Some(cmd @ ("plan" | "qa")) => return bootstrap::plan(cmd, args.as_slice()),
        Some(cmd @ ("decide" | "deliver")) => return bootstrap::approval(cmd, args.as_slice()),
        Some("run") => return bootstrap::start(args.collect()),
        Some("doctor") => {}
        command => {
            let Some(output) = info_output(command.unwrap_or_default(), args.as_slice(), usage)
            else {
                return invalid();
            };
            print!("{output}");
            return ExitCode::SUCCESS;
        }
    }
    let Some((en, online)) = options(args) else {
        return invalid();
    };
    doctor::run(en, online);
    ExitCode::SUCCESS
}

fn info_output(command: &str, args: &[std::ffi::OsString], usage: &str) -> Option<String> {
    match (command, args) {
        ("--help", _) => Some(format!("{usage}\n{}\n", bootstrap::feedback::USAGE)),
        ("roles", [action]) if action == "list" => Some(bootstrap::roles::list()),
        ("teams", [action, preset]) if action == "show" => {
            bootstrap::roles::template(preset.to_str()?)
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
