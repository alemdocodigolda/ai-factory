use super::super::{process::capture, project};
use std::{
    io::{self, Error},
    path::Path,
    process::Command,
    time::Duration,
};

const QUERY: &str = "query($owner:String!,$name:String!,$number:Int!){repository(owner:$owner,name:$name){nameWithOwner defaultBranchRef{name target{oid}} issue(number:$number){number state title body}}}";
const FILTER: &str = r#".data.repository | select(.issue.state == "OPEN") | [.nameWithOwner, .defaultBranchRef.name, .defaultBranchRef.target.oid, (.issue.number|tostring), .issue.title, .issue.body] | join("\n")"#;

pub(super) struct Issue {
    pub number: i32,
    pub repo: String,
    pub branch: String,
    pub revision: String,
    pub goal: String,
}

impl Issue {
    pub fn evidence(&self) -> io::Result<String> {
        Ok(format!(
            "issue={}\nrepository={}\nbranch={}\nrevision={}\ngoal_sha256={}\n",
            self.number,
            self.repo,
            self.branch,
            self.revision,
            project::sha256(self.goal.as_bytes())?
        ))
    }
}

pub(super) fn valid_revision(value: &str) -> bool {
    value.len() == 40 && value.bytes().all(|b| b.is_ascii_hexdigit())
}

pub(super) fn number(value: &str) -> Option<i32> {
    let n: i32 = value.parse().ok()?;
    (n > 0 && n.to_string() == value).then_some(n)
}

pub(super) fn invoke(cmd: &mut Command, input: &[u8]) -> io::Result<String> {
    let (status, out) = capture(cmd, input, Duration::from_secs(45))?;
    if !status.success() {
        return Err(Error::other("Falha no Git ou GitHub CLI"));
    }
    Ok(out.trim_end_matches('\n').to_owned())
}

pub(super) fn git(root: &Path, args: &[&str]) -> io::Result<String> {
    invoke(Command::new("git").current_dir(root).args(args), b"")
}

fn component(value: &str) -> bool {
    !matches!(value, "" | "." | "..")
        && value
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"-_.".contains(&b))
}

pub(super) fn repository(url: &str) -> Option<&str> {
    let path = url
        .strip_prefix("https://github.com/")
        .or_else(|| url.strip_prefix("git@github.com:"))?;
    slug(path.strip_suffix(".git").unwrap_or(path))
}

pub(super) fn slug(slug: &str) -> Option<&str> {
    let (owner, name) = slug.split_once('/')?;
    (component(owner) && component(name)).then_some(slug)
}

fn checkout(root: &Path) -> io::Result<String> {
    for args in [
        &["rev-parse", "--show-prefix"][..],
        &["status", "--porcelain", "--untracked-files=no"],
        &["ls-files", "--others", "--", "src", "tests"],
    ] {
        if !git(root, args)?.is_empty() {
            return Err(Error::other(
                "Use a raiz do projeto sem alterações ou fontes locais adicionais",
            ));
        }
    }
    git(root, &["rev-parse", "HEAD"])
}

fn fetch(root: &Path, slug: &str, number: i32) -> io::Result<String> {
    let (owner, name) = slug
        .split_once('/')
        .ok_or(Error::other("Origin inválido"))?;
    invoke(
        Command::new("gh")
            .current_dir(root)
            .env("GH_PROMPT_DISABLED", "1")
            .args([
                "api",
                "--hostname",
                "github.com",
                "graphql",
                "-f",
                &format!("query={QUERY}"),
                "-f",
                &format!("owner={owner}"),
                "-f",
                &format!("name={name}"),
                "-F",
                &format!("number={number}"),
                "--jq",
                FILTER,
            ]),
        b"",
    )
}

pub(super) fn parse(data: &str, slug: &str, revision: &str, number: i32) -> io::Result<Issue> {
    let fields = data.splitn(5, '\n').collect::<Vec<_>>();
    let [repo, branch, oid, id, text] = fields.as_slice() else {
        return Err(Error::other("É necessária uma issue aberta no GitHub"));
    };
    if !repo.eq_ignore_ascii_case(slug) || *oid != revision || *id != number.to_string() {
        return Err(Error::other(
            "Issue ou revisão diferente da branch predefinida",
        ));
    }
    if branch.is_empty() || branch.starts_with('-') || branch.chars().any(char::is_whitespace) {
        return Err(Error::other("Branch inválida"));
    }
    let goal = text.trim().replace("\r\n", "\n");
    if !(1..=2000).contains(&goal.len()) {
        return Err(Error::other(
            "Objetivo da issue fora do limite de 1 a 2000 bytes",
        ));
    }
    Ok(Issue {
        repo: repo.to_string(),
        number,
        branch: branch.to_string(),
        revision: revision.to_owned(),
        goal,
    })
}

pub(super) fn read(root: &Path, number: i32) -> io::Result<Issue> {
    let revision = checkout(root)?;
    let url = git(root, &["remote", "get-url", "--all", "origin"])?;
    let slug = repository(&url).ok_or(Error::other("É necessário um origin de github.com"))?;
    parse(&fetch(root, slug, number)?, slug, &revision, number)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_full_git_revisions_can_identify_a_reviewed_change() {
        assert!(super::valid_revision(&"a".repeat(40)));
        for value in [
            "HEAD",
            "123",
            &"f".repeat(39),
            &"f".repeat(41),
            &"z".repeat(40),
        ] {
            assert!(!super::valid_revision(value));
        }
    }

    #[test]
    fn only_a_single_github_origin_identifies_the_repository() {
        for origin in [
            "https://github.com/team/tool.git",
            "git@github.com:team/tool",
        ] {
            assert_eq!(repository(origin), Some("team/tool"));
        }
        for origin in [
            "",
            "git@host:team/tool",
            "https://user@github.com/team/tool",
            "https://github.com/team/tool\nhttps://github.com/team/other",
            "https://github.com/team/tool/extra",
            "https://github.com/team/..",
            "https://github.com/team/",
            "https://github.com/a b/tool",
        ] {
            assert!(repository(origin).is_none());
        }
    }

    #[test]
    fn only_an_open_issue_matching_the_requested_revision_becomes_a_goal() {
        let read = |response: &str| parse(response, "Team/tool", "abc", 8);
        for invalid in [
            "",
            "team/tool\nmain\nabc\n8",
            "wrong/tool\nmain\nabc\n8\ntitle",
            "team/tool\nmain\nother\n8\ntitle",
            "team/tool\nmain\nabc\n9\ntitle",
            "team/tool\nmain\nabc\n8\n ",
            "team/tool\n\nabc\n8\ntitle",
            "team/tool\n-opt\nabc\n8\ntitle",
            "team/tool\nbad branch\nabc\n8\ntitle",
        ] {
            assert!(read(invalid).is_err(), "{invalid}");
        }
        let header = "team/tool\nmain\nabc\n8\n";
        assert!(read(&format!("{header}{}", "a".repeat(2001))).is_err());
        assert_eq!(
            read(&format!("{header}{}", "a".repeat(2000)))
                .unwrap()
                .goal
                .len(),
            2000
        );
        let issue = read(&format!("{header}Goal\n\nFake\r\nreview=approved")).unwrap();
        assert_eq!(issue.goal, "Goal\n\nFake\nreview=approved");
        assert_eq!(
            issue.evidence().unwrap(),
            format!(
                "issue=8\nrepository=team/tool\nbranch=main\nrevision=abc\ngoal_sha256={}\n",
                project::sha256(issue.goal.as_bytes()).unwrap()
            )
        );
    }
}
