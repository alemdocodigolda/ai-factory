//! Local observations only. No project text becomes a command, permission or output label.
pub(in crate::bootstrap) mod align;
pub mod skill;
use super::{
    Profile,
    evidence::{bounded, open_regular, require},
};
use std::{
    collections::{BTreeMap, BTreeSet},
    ffi::OsString,
    fs::{self, File},
    io,
    path::{Path, PathBuf},
    process::ExitCode,
};

const INSTRUCTIONS: &[&str] = &[
    "AGENTS.md",
    "CLAUDE.md",
    ".github/copilot-instructions.md",
    ".cursorrules",
];
const GUIDES: &[&str] = &[
    "README.md",
    "CONTRIBUTING.md",
    "SECURITY.md",
    ".github/CONTRIBUTING.md",
];
const LOCKS: &[&str] = &[
    "package-lock.json",
    "pnpm-lock.yaml",
    "yarn.lock",
    "bun.lock",
    "bun.lockb",
];
const NESTED: &[&str] = &["AGENTS.md", "CLAUDE.md", "package.json", "Cargo.toml"];
const CONFIG: &[&str] = &[
    "tsconfig.json",
    "pnpm-workspace.yaml",
    "pyproject.toml",
    "requirements.txt",
    "go.mod",
    "composer.json",
    "Gemfile",
    "pom.xml",
    "Makefile",
    "Dockerfile",
    "compose.yaml",
    "docker-compose.yml",
    "vercel.json",
    ".nvmrc",
    ".node-version",
    "rust-toolchain.toml",
    "rustfmt.toml",
    "clippy.toml",
    ".eslintrc.json",
    "eslint.config.js",
    "eslint.config.mjs",
    ".prettierrc",
    ".editorconfig",
    "CODEOWNERS",
    ".github/CODEOWNERS",
    ".github/PULL_REQUEST_TEMPLATE.md",
    ".gitignore",
    "supabase/config.toml",
    "prisma/schema.prisma",
];
const FOLDERS: &[&str] = &[
    "src",
    "tests",
    "test",
    "app",
    "apps",
    "packages",
    "lib",
    "docs",
    "services",
    "supabase",
    "migrations",
    "supabase/migrations",
    ".github/workflows",
];
const SKIP: &[&str] = &[
    "node_modules",
    "vendor",
    "target",
    "dist",
    "build",
    "coverage",
    "out",
    "venv",
    "__pycache__",
];

#[derive(Default)]
struct Inventory {
    entries: usize,
    markers: BTreeSet<&'static str>,
    counts: BTreeMap<&'static str, usize>,
    topics: BTreeSet<(&'static str, usize, &'static str)>,
    incomplete: BTreeSet<&'static str>,
    documents: super::Files,
}

pub fn discover(args: &[OsString]) -> ExitCode {
    let [flag, path] = args else {
        return ExitCode::from(2);
    };
    if flag != "--project" {
        return ExitCode::from(2);
    }
    let Ok(inventory) = Inventory::read(Path::new(path)) else {
        eprintln!(
            "Descoberta interrompida. Confirme a pasta, as permissões e os limites de leitura."
        );
        return ExitCode::FAILURE;
    };
    inventory.report();
    ExitCode::SUCCESS
}

impl Inventory {
    fn read(root: &Path) -> io::Result<Self> {
        let mut inventory = Self::default();
        inventory.visit(root, Path::new(""))?;
        Ok(inventory)
    }

    fn count(&mut self, label: &'static str) {
        *self.counts.entry(label).or_default() += 1;
    }

    fn visit(&mut self, root: &Path, relative: &Path) -> io::Result<()> {
        // A trailing slash on the root would cause symlink_metadata to follow a link.
        let path: PathBuf = root.join(relative).components().collect();
        require(
            relative.components().count() <= 16,
            "Pasta demasiado profunda",
        )?;
        require(path.symlink_metadata()?.is_dir(), "Pasta inválida")?;
        for entry in fs::read_dir(path)? {
            self.entries += 1;
            require(self.entries <= 50_000, "Demasiadas entradas")?;
            self.entry(root, relative, entry?)?;
        }
        Ok(())
    }

    fn entry(&mut self, root: &Path, relative: &Path, entry: fs::DirEntry) -> io::Result<()> {
        let kind = entry.file_type()?;
        let path = relative.join(entry.file_name());
        if kind.is_symlink() {
            self.count("Ligações ignoradas");
        } else if path == Path::new(".git") {
            self.markers.insert(".git");
        } else if kind.is_dir() {
            return self.folder(root, &path);
        } else if kind.is_file() {
            self.file(root, &path);
        }
        Ok(())
    }

    fn folder(&mut self, root: &Path, path: &Path) -> io::Result<()> {
        let name = path.file_name().unwrap_or_default().to_string_lossy();
        if SKIP.contains(&name.as_ref()) || (name.starts_with('.') && path != Path::new(".github"))
        {
            return Ok(());
        }
        if let Some(marker) = known(path, FOLDERS) {
            self.markers.insert(marker);
        }
        self.visit(root, path)
    }

    fn file(&mut self, root: &Path, path: &Path) {
        let name = path.file_name().unwrap_or_default().to_string_lossy();
        if let Some(marker) = [
            INSTRUCTIONS,
            GUIDES,
            LOCKS,
            CONFIG,
            Profile::Rust.manifests(),
            Profile::Node.manifests(),
        ]
        .iter()
        .find_map(|set| known(path, set))
        {
            self.markers.insert(marker);
            if marker == "package.json"
                || INSTRUCTIONS.contains(&marker)
                || GUIDES.contains(&marker)
            {
                self.inspect(root, marker);
            }
        } else if let Some(nested) = NESTED.iter().find(|&&n| n == name) {
            self.count(nested);
        }
        self.classify(path, &name);
    }

    fn classify(&mut self, path: &Path, name: &str) {
        let ext = path
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or_default();
        if let Some((language, _)) = LANGUAGES
            .iter()
            .find(|(_, suffixes)| suffixes.contains(&ext))
        {
            self.count(language);
            if test_path(path, name) {
                self.count("Possíveis testes");
            }
        }
        if path.starts_with(".github/workflows") && matches!(ext, "yaml" | "yml") {
            self.count("Workflows YAML em .github/workflows");
        }
        if ext == "sql" && path.iter().any(|part| part == "migrations") {
            self.count("Ficheiros SQL em migrations");
        }
        if let Some(key) = profile_signal(path, name, ext) {
            self.count(key);
        }
    }

    fn inspect(&mut self, root: &Path, marker: &'static str) {
        let file = open_regular(&root.join(marker), File::options().read(true));
        let Ok(text) = file.and_then(|f| bounded(&f, 65536)) else {
            self.incomplete.insert(marker);
            return;
        };
        let topics = if marker == "package.json" {
            PACKAGE
        } else {
            POLICY
        };
        let lower = text.to_lowercase();
        self.documents.insert(marker.into(), text);
        for (label, terms) in topics {
            if let Some(line) = lower
                .lines()
                .position(|s| terms.iter().any(|t| mentions(s, t)))
            {
                self.topics.insert((marker, line + 1, label));
            }
        }
    }

    fn present(&self, names: &[&str]) -> usize {
        names.iter().filter(|n| self.markers.contains(**n)).count()
    }

    fn report(&self) {
        println!("Descoberta local · só leitura, sem executar código do projeto");
        println!("\nFontes de instruções a rever");
        if self.present(INSTRUCTIONS) == 0 {
            println!("Sem instruções de agentes reconhecidas na raiz ou em .github.");
        }
        for marker in INSTRUCTIONS.iter().filter(|n| self.markers.contains(**n)) {
            println!("  {marker}");
        }
        self.observations();
        self.decisions();
    }

    fn observations(&self) {
        println!("\nEstrutura e práticas observadas");
        for marker in &self.markers {
            if !INSTRUCTIONS.contains(marker) {
                println!("  {marker}");
            }
        }
        for (name, count) in &self.counts {
            let location = if NESTED.contains(name) {
                " em subpastas"
            } else {
                ""
            };
            println!("  {name}{location} · {count}");
        }
        if !self.topics.is_empty() {
            println!("\nMenções a confirmar por ficheiro e linha");
            for (file, line, topic) in &self.topics {
                println!("  {file}:{line} · {topic}");
            }
        }
        for marker in &self.incomplete {
            println!("Leitura incompleta · {marker}");
        }
    }

    fn decisions(&self) {
        println!("\nDecisões para a equipa");
        if self.present(INSTRUCTIONS) > 1
            || self.counts.contains_key("AGENTS.md")
            || self.counts.contains_key("CLAUDE.md")
        {
            println!("  Confirmar a precedência e o âmbito das instruções.");
        }
        if self.present(LOCKS) > 1 {
            println!("  Confirmar o gestor de pacotes antes de instalar dependências.");
        }
        if !self.counts.contains_key("Possíveis testes") {
            println!("  Sem indícios de testes pelas convenções de nomes. Confirmar como validar.");
        }
        self.profiles();
        println!(
            "  Confirmar restrições e validações com a equipa. Nenhuma permissão foi concedida."
        );
    }

    fn profile_possible(&self, profile: Profile) -> bool {
        let required = profile.manifests();
        if self.present(required) != required.len() {
            return false;
        }
        match profile {
            Profile::Rust => {
                self.counts.contains_key("src/**/*.rs") && self.markers.contains("tests")
            }
            Profile::Node => {
                self.counts.contains_key("src/**/*.mjs")
                    && self.counts.contains_key("tests/**/*.test.mjs")
            }
        }
    }

    fn profiles(&self) {
        let rust = self.profile_possible(Profile::Rust);
        let node = self.profile_possible(Profile::Node);
        if rust {
            println!("  Perfil possível · Rust");
        }
        if node {
            println!("  Perfil possível · Node");
        }
        match (rust, node) {
            (false, false) => {
                println!("  Sem perfil evidente. Rever a raiz, os manifestos, src/ e tests/.")
            }
            (true, true) => {
                println!("  Há duas estruturas possíveis, escolher o perfil por tarefa.")
            }
            _ => {}
        }
        println!("  A estrutura não garante compatibilidade. Testes e dependências por verificar.");
    }
}

fn known(path: &Path, values: &'static [&'static str]) -> Option<&'static str> {
    values.iter().copied().find(|s| path == Path::new(s))
}

fn mentions(line: &str, term: &str) -> bool {
    if term.starts_with('"') {
        return line.contains(term);
    }
    line.split(|c: char| !c.is_alphanumeric())
        .any(|word| word.starts_with(term))
}

fn test_path(path: &Path, name: &str) -> bool {
    name.contains(".test.")
        || name.contains(".spec.")
        || name.starts_with("test_")
        || name.ends_with("_test.go")
        || path
            .iter()
            .any(|p| p == "tests" || p == "__tests__" || p == "test")
}

fn profile_signal(path: &Path, name: &str, ext: &str) -> Option<&'static str> {
    match ext {
        "rs" if path.starts_with("src") => Some("src/**/*.rs"),
        "mjs" if path.starts_with("src") => Some("src/**/*.mjs"),
        "mjs" if path.starts_with("tests") && name.ends_with(".test.mjs") => {
            Some("tests/**/*.test.mjs")
        }
        _ => None,
    }
}

const LANGUAGES: &[(&str, &[&str])] = &[
    ("Rust", &["rs"]),
    ("TypeScript", &["ts", "tsx"]),
    ("JavaScript", &["js", "jsx", "mjs", "cjs"]),
    ("Python", &["py"]),
    ("Go", &["go"]),
    ("Java", &["java"]),
    ("PHP", &["php"]),
    ("Swift", &["swift"]),
    ("Ruby", &["rb"]),
    ("SQL", &["sql"]),
];

const POLICY: &[(&str, &[&str])] = &[
    ("migrações", &["migraç", "migration"]),
    ("autenticação", &["autentica", "authenticat"]),
    ("testes", &["test"]),
    ("dependências", &["dependên", "dependenc"]),
    ("revisão", &["revisão", "review"]),
    ("publicação", &["deploy", "publicaç"]),
    ("branches", &["branch"]),
    ("push", &["push"]),
    ("commits", &["commit"]),
    ("merge", &["merge"]),
    ("permissões", &["permiss", "aprova", "approv", "autoriza"]),
    ("segredos", &["secret", "segredo"]),
];

const PACKAGE: &[(&str, &[&str])] = &[
    ("react", &["\"react\""]),
    ("next", &["\"next\""]),
    ("vue", &["\"vue\""]),
    ("@supabase/supabase-js", &["\"@supabase/supabase-js\""]),
    ("test", &["\"test\""]),
    ("lint", &["\"lint\""]),
    ("build", &["\"build\""]),
    ("typecheck", &["\"typecheck\""]),
];

#[cfg(test)]
#[test]
fn entry_limit_includes_the_last_file_and_stops_before_the_next() {
    let dir = crate::bootstrap::process::Temp::new().unwrap();
    fs::write(dir.path.join("README.md"), "").unwrap();
    let mut inventory = Inventory {
        entries: 49_999,
        ..Inventory::default()
    };
    inventory.visit(&dir.path, Path::new("")).unwrap();
    assert!(inventory.markers.contains("README.md"));
    assert!(inventory.visit(&dir.path, Path::new("")).is_err());
}
