pub(crate) mod checks;
mod ollama;
mod tools;
use checks::read;

pub fn run(en: bool, online: bool) {
    let tr: fn(&'static str, &'static str) -> &'static str =
        if en { |_, en| en } else { |pt, _| pt };
    let unknown = tr("desconhecido", "unknown");
    let show = |label: &str, value: Option<&str>| println!("{label}: {}", value.unwrap_or(unknown));
    let sys = |key: &str| read("/usr/sbin/sysctl", &["-n", key]);
    show("CPU", sys("machdep.cpu.brand_string").as_deref());
    show(
        "macOS",
        read("/usr/bin/sw_vers", &["-productVersion"]).as_deref(),
    );
    show(
        tr("Arquitetura", "Architecture"),
        read("/usr/bin/uname", &["-m"]).as_deref(),
    );
    let ram = sys("hw.memsize")
        .and_then(|s| s.parse::<u64>().ok())
        .map(|n| format!("{} GiB", n >> 30));
    show(tr("Memória", "Memory"), ram.as_deref());
    show(
        tr("Pressão de memória", "Memory pressure"),
        checks::pressure(sys("kern.memorystatus_vm_pressure_level").as_deref(), en),
    );
    let space = checks::free_space().map(|n| format!("{:.1} GiB", n as f64 / 1048576.0));
    show(tr("Espaço livre", "Free space"), space.as_deref());
    show("Metal", checks::metal().as_deref());
    tools::report(tr);
    for key in ["user.name", "user.email"] {
        let state = checks::git_setting(key).map(|set| {
            if set {
                tr("configurado", "configured")
            } else {
                tr("por configurar", "unset")
            }
        });
        show(key, state);
    }
    let auth = if !online {
        tr("não verificado", "not checked")
    } else if checks::github() {
        tr("autenticado", "authenticated")
    } else {
        tr("não confirmado", "unconfirmed")
    };
    show("GitHub", Some(auth));
    let count = ollama::models().map(|n| n.to_string());
    let service = if count.is_some() {
        tr("disponível", "available")
    } else {
        tr("não confirmado", "unconfirmed")
    };
    show(tr("Serviço Ollama", "Ollama service"), Some(service));
    show(tr("Modelos Ollama", "Ollama models"), count.as_deref());
}
