use super::{Files, Run, Summary, project, require};
use crate::bootstrap::{
    process::{Temp, capture},
    validate,
};
use std::{
    fs,
    io::{self, Error},
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

const LIMIT: Duration = Duration::from_secs(900);
const CARGO: &str = "/opt/homebrew/bin/cargo";
const PYTHON: &str = "/opt/homebrew/bin/python3.12";

// Keep the analyzer's read-only imports separate from the tested code. Its
// launchers may install packages, so load only the existing offline modules.
fn copy(src: &Path, dest: &Path) -> io::Result<()> {
    let kind = src.symlink_metadata()?.file_type();
    if kind.is_file() {
        fs::copy(src, dest)?;
        return Ok(());
    }
    require(kind.is_dir(), "Módulo inválido")?;
    fs::create_dir(dest)?;
    copy_entries(src, dest)
}

fn copy_entries(src: &Path, dest: &Path) -> io::Result<()> {
    for entry in fs::read_dir(src)? {
        let item = entry?;
        if item.file_name() != "__pycache__" {
            copy(&item.path(), &dest.join(item.file_name()))?;
        }
    }
    Ok(())
}

fn trusted(src: &Path, dest: &Path, project: &Path) -> io::Result<()> {
    require(
        !src.canonicalize()?.starts_with(project),
        "Ferramenta no projeto",
    )?;
    copy(src, dest)
}

fn copy_tools(work: &Path, project: &Path) -> io::Result<()> {
    let home = std::env::home_dir().ok_or(Error::other("Sem diretório pessoal"))?;
    let tools = home.join("tools");
    let packages = work.join("analyzers");
    fs::create_dir(&packages)?;
    let site = tools.join("crapper/.venv/lib/python3.12/site-packages");
    let root = project.canonicalize()?;
    for name in [
        "crapper",
        "dryer",
        "mutator",
        "tree_sitter",
        "tree_sitter_language_pack",
    ] {
        let path = if name.starts_with("tree_") {
            site.join(name)
        } else {
            tools.join(name).join("src").join(name)
        };
        trusted(&path, &packages.join(name), &root)?;
    }
    grammar(&home, work, &root)
}

fn grammar(home: &Path, work: &Path, root: &Path) -> io::Result<()> {
    let cache = "Library/Caches/tree-sitter-language-pack/v1.28.0";
    fs::create_dir_all(work.join(cache).join("libs"))?;
    for name in ["manifest.json", "libs/libtree_sitter_rust_orchard.dylib"] {
        let path = home.join(cache).join(name);
        trusted(&path, &work.join(cache).join(name), root)?;
    }
    Ok(())
}

fn instrument(work: &Path, expected: usize) -> io::Result<()> {
    let source = work.join("input");
    let build = work.join("build");
    fs::create_dir(&build)?;
    let cargo = || {
        let mut cmd = validate::isolated(&source, &build);
        cmd.env("RUSTFLAGS", "-C instrument-coverage")
            .env("LLVM_PROFILE_FILE", build.join("%p-%m.profraw"))
            .args([CARGO, "test", "--frozen"]);
        cmd
    };
    let (built, objects) = capture(
        cargo().args(["--no-run", "--message-format=json"]),
        b"",
        LIMIT,
    )?;
    require(built.success(), "Compilação sem cobertura")?;
    fs::write(work.join("artifacts"), objects)?;
    let (status, out) = capture(&mut cargo(), b"", LIMIT)?;
    verified_count(status.success(), &out, expected)
}

fn verified_count(success: bool, out: &str, expected: usize) -> io::Result<()> {
    let count = validate::tests(success, out)?;
    require(
        expected.checked_add(1) == Some(count),
        "Conjunto de testes diferente",
    )
}

fn analyse(work: &Path, out: &Path, changed: &[&PathBuf]) -> io::Result<String> {
    let (status, summary) = capture(
        validate::isolated(work, out)
            .env("HOME", work)
            .args([PYTHON, "-I", "-B", "-S", "-c", ANALYSE])
            .args(changed),
        b"",
        LIMIT,
    )?;
    require(status.success(), "Ferramentas locais indisponíveis")?;
    Ok(summary)
}

fn fresh_test(files: &Files, limit: Duration, expected: usize) -> io::Result<bool> {
    let copy = Temp::new()?;
    let root = copy.path.join("input");
    project::save(&root, files)?;
    let build = Temp::new()?;
    let (status, out) = capture(
        validate::isolated(&root, &build.path).args([CARGO, "test", "--frozen"]),
        b"",
        limit,
    )?;
    mutation_result(status.code(), &out, expected)
}

fn mutation_result(code: Option<i32>, out: &str, expected: usize) -> io::Result<bool> {
    if code == Some(0) {
        verified_count(true, out, expected)?;
        return Ok(false);
    }
    require(
        code == Some(101) && out.lines().any(|s| s.starts_with("test result: FAILED.")),
        "Falha de compilação ou de execução",
    )?;
    Ok(true)
}

fn parse(line: &str) -> io::Result<(Summary, usize)> {
    let fields = line.split_whitespace().collect::<Vec<_>>();
    let [functions, coverage, crap, duplicates, uncovered, sites] = fields.as_slice() else {
        return Err(Error::other("Evidência incompleta"));
    };
    let data = Summary {
        functions: functions.parse().map_err(Error::other)?,
        coverage: coverage.parse().map_err(Error::other)?,
        crap: crap.parse().map_err(Error::other)?,
        duplicates: duplicates.parse().map_err(Error::other)?,
        uncovered: uncovered.parse().map_err(Error::other)?,
        ..Summary::default()
    };
    data.scores()?;
    Ok((data, sites.parse().map_err(Error::other)?))
}

fn variant(
    output: &Path,
    i: usize,
    name: &str,
    files: &Files,
    changed: &[&PathBuf],
) -> io::Result<Files> {
    let mut mutant = files.clone();
    let path = Path::new(name);
    require(
        changed.iter().any(|file| file.as_path() == path),
        "Mutação fora de âmbito",
    )?;
    let source = project::regular(&output.join(i.to_string()))?;
    require(source != files[path], "Mutação vazia")?;
    mutant.insert(path.into(), source);
    Ok(mutant)
}

fn mutations(
    text: &str,
    output: &Path,
    files: &Files,
    changed: &[&PathBuf],
    mut run: impl FnMut(&Files, Duration) -> io::Result<bool>,
) -> io::Result<Summary> {
    let mut lines = text.lines();
    let (mut summary, sites) = parse(lines.next().unwrap_or_default())?;
    require(lines.clone().count() == sites, "Mutações incompletas")?;
    let started = Instant::now();
    for (i, name) in lines.enumerate() {
        let mutant = variant(output, i, name, files, changed)?;
        let remaining = LIMIT
            .checked_sub(started.elapsed())
            .ok_or(Error::other("Tempo esgotado"))?;
        if run(&mutant, remaining)? {
            summary.killed += 1;
        } else {
            summary.survived += 1;
        }
    }
    Ok(summary)
}

fn with_test(files: &Files, test: &str) -> io::Result<Files> {
    let mut input = files.clone();
    require(
        input
            .insert("tests/factory_acceptance.rs".into(), test.into())
            .is_none(),
        "Nome reservado",
    )?;
    Ok(input)
}

fn prepare(work: &Path, run: &Run<'_>, files: &Files) -> io::Result<Files> {
    copy_tools(work, run.root)?;
    let input = with_test(files, &run.test)?;
    project::save(&work.join("input"), &input)?;
    project::save(&work.join("base"), &run.base)?;
    Ok(input)
}

pub(super) fn measure(run: &Run<'_>, files: &Files, passed: usize) -> io::Result<Summary> {
    let work = Temp::new()?;
    let out = Temp::new()?;
    let changed = files
        .keys()
        .filter(|path| run.base.get(*path) != files.get(*path))
        .collect::<Vec<_>>();
    require(!changed.is_empty(), "Sem alterações")?;
    let input = prepare(&work.path, run, files)?;
    instrument(&work.path, passed)?;
    let result = analyse(&work.path, &out.path, &changed)?;
    mutations(&result, &out.path, &input, &changed, |files, limit| {
        fresh_test(files, limit, passed)
    })
}

// This bridge uses the installed tools' Rust parsers and Mutator's own site
// discovery and replacements. Only the coordinator executes tests, in a fresh
// sandbox per mutation. No test process can write to the analyzer's output.
const ANALYSE: &str = r#"
# Run only preinstalled analyzers, never checkout modules or their launch scripts.
import difflib, json, os, subprocess, sys
from pathlib import Path
work = Path.cwd()
root = work / 'input'
out = Path(os.environ['TMPDIR'])
sys.path.insert(0, str(work / 'analyzers'))
from crapper.coverage import CoverageBundle, parse_lcov
from crapper.crap import make_entry
from crapper.languages import functions_in_file
from dryer.scan import scan_files, find_duplicates
from mutator.functions import sites_in_file
from mutator.sites import apply_site

def coverage():
    llvm = '/opt/homebrew/opt/llvm/bin/'
    binaries = []
    for line in (work/'artifacts').read_text().splitlines():
        obj = json.loads(line)
        if obj['reason'] == 'compiler-artifact' and obj['executable']:
            binary = Path(obj['executable']).resolve(strict=True)
            if not binary.is_relative_to(work/'build/target'):
                raise ValueError()
            binaries.extend(['-object', binary])
    raw = list((work/'build').glob('*.profraw'))
    if not raw or not binaries:
        raise ValueError()
    profile = out/'profile'
    subprocess.run([llvm+'llvm-profdata','merge','-sparse',*raw,'-o',profile],check=True)
    data = subprocess.check_output([llvm+'llvm-cov','export','-format=lcov','-instr-profile='+str(profile),*binaries[1:]])
    return parse_lcov(data.decode())

def changes(before, after):
    diff = difflib.SequenceMatcher(None, before.splitlines(), after.splitlines(), autojunk=False)
    return {i for tag,_,_,a,b in diff.get_opcodes() if tag != 'equal' for i in range(a+1,max(a+2,b+1))}

def affected(span):
    return not changed.get(span.file,set()).isdisjoint(range(span.start_line,span.end_line+1))

lcov = coverage()
changed, scores, mutants = {}, [], []
uncovered = 0
for name in sys.argv[1:]:
    path = root/name
    source = path.read_bytes().decode()
    before = work/'base'/name
    lines = changes(before.read_text() if before.exists() else '', source)
    changed[name] = lines
    hits = lcov[str(path)]
    bundle = CoverageBundle(lcov={name:hits})
    for fn in functions_in_file('rust',source,name,str(root)):
        if not lines.isdisjoint(range(fn.start_line,fn.end_line+1)):
            scores.append(make_entry(fn,bundle.percent_for(fn)))
    covered = {n for n,(count,_) in hits.items() if count}
    for site in sites_in_file(source,path,root,name):
        if site.line not in lines:
            continue
        if site.line not in covered and site.anchor_line not in covered:
            uncovered += 1
            continue
        change = apply_site(source,site.start,site.end,site.mutant)
        (out/str(len(mutants))).write_bytes(change.encode())
        mutants.append(name)
entries, warnings = scan_files(sorted((root/'src').rglob('*.rs')),root,1,1)
if warnings or not entries or not scores:
    raise ValueError()
pairs = find_duplicates(entries,0.8)
duplicates = sum(affected(pair.left) or affected(pair.right) for pair in pairs)
print(len(scores),min(s.coverage for s in scores),max(s.crap for s in scores),duplicates,uncovered,len(mutants))
for name in mutants:
    print(name)
"#;

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_a_failed_test_can_kill_a_mutation() {
        let green = "test result: ok. 2 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out;";
        let red = "test result: FAILED. 1 passed; 1 failed;";
        assert!(!mutation_result(Some(0), green, 1).unwrap());
        assert!(mutation_result(Some(0), green, 2).is_err());
        assert!(mutation_result(Some(101), red, 1).unwrap());
        assert!(mutation_result(Some(101), "compile error", 1).is_err());
        assert!(mutation_result(Some(1), red, 1).is_err());
        assert!(mutation_result(None, red, 1).is_err());
    }
    #[test]
    fn a_project_cannot_provide_an_analyzer_or_replace_the_acceptance_case() {
        let tmp = Temp::new().unwrap();
        let package = tmp.path.join("module");
        fs::create_dir(&package).unwrap();
        fs::create_dir(package.join("__pycache__")).unwrap();
        fs::write(package.join("cli.py"), "local").unwrap();
        let dest = tmp.path.join("copy");
        assert!(trusted(&package, &dest, &tmp.path).is_err());
        copy(&package, &dest).unwrap();
        assert!(!dest.join("__pycache__").exists());
        assert_eq!(fs::read_to_string(dest.join("cli.py")).unwrap(), "local");
        let files = with_test(&Files::new(), "approved").unwrap();
        assert!(with_test(&files, "replacement").is_err());
    }
    #[test]
    fn fake_tools_cannot_substitute_or_omit_a_mutation() {
        let tmp = Temp::new().unwrap();
        let path = PathBuf::from("src/a.rs");
        let files = Files::from([(path.clone(), "original".into())]);
        let never = |_: &Files, _| -> io::Result<bool> { panic!("unexpected test") };
        let run = |text: &str| mutations(text, &tmp.path, &files, &[&path], never);
        for bad in [
            "",
            "0 100 1 0 0 0",
            "1 100 NaN 0 0 0",
            "1 100 0 0 0 0",
            "1 100 1 0 0 1",
            "1 100 1 0 0 1\nsrc/b.rs",
        ] {
            assert!(run(bad).is_err(), "{bad}");
        }
        let one = "1 100 1 0 0 1\nsrc/a.rs";
        assert!(run(one).is_err());
        fs::write(tmp.path.join("0"), "original").unwrap();
        assert!(run(one).is_err());
        assert_eq!(run("1 100 1 0 0 0").unwrap().verdict(), "unavailable");
    }
    #[test]
    fn fake_sites_are_independent_and_execution_errors_are_not_kills() {
        let tmp = Temp::new().unwrap();
        let path = PathBuf::from("src/a.rs");
        let files = Files::from([(path.clone(), "original".into())]);
        let text = "2 75 4 0 1 2\nsrc/a.rs\nsrc/a.rs";
        fs::write(tmp.path.join("0"), "first").unwrap();
        fs::write(tmp.path.join("1"), "second").unwrap();
        let summary = mutations(text, &tmp.path, &files, &[&path], |copy, _| {
            Ok(copy[&path] == "first")
        })
        .unwrap();
        assert_eq!(summary.killed, 1);
        assert_eq!(summary.survived, 1);
        assert_eq!(summary.uncovered, 1);
        assert_eq!(summary.verdict(), "review");
        assert_eq!(files[&path], "original");
        assert!(
            mutations(text, &tmp.path, &files, &[&path], |_, _| Err(Error::other(
                "tool failed"
            )))
            .is_err()
        );
    }
}
