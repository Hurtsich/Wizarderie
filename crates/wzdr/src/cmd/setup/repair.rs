//! The gesture that repairs a sandbox that does not run, for Linux and for macOS.

use std::path::Path;

use crate::text::{pick, tr};
use wzdr_sandbox::Backend;

/// The kernel's settings that forbid bubblewrap its user namespaces, as `/proc/sys` holds them.
#[derive(Default)]
struct Userns {
    /// `kernel.unprivileged_userns_clone` (Debian).
    clone: Option<u64>,
    /// `user.max_user_namespaces`.
    max: Option<u64>,
    /// `kernel.apparmor_restrict_unprivileged_userns` (Ubuntu and its derivatives).
    apparmor: Option<u64>,
}

impl Userns {
    fn read(root: &Path) -> Userns {
        let read = |name: &str| std::fs::read_to_string(root.join(name)).ok()?.trim().parse().ok();
        Userns {
            clone: read("kernel/unprivileged_userns_clone"),
            max: read("user/max_user_namespaces"),
            apparmor: read("kernel/apparmor_restrict_unprivileged_userns"),
        }
    }
}

/// What to do about `backend`, which does not run: a program that is missing is installed, one the
/// system refuses is allowed.
pub(super) fn advice(macos: bool, backend: &Backend) -> String {
    let missing = matches!(backend, Backend::Unavailable { .. });
    words(macos, missing, &Userns::read(Path::new("/proc/sys")))
}

fn words(macos: bool, missing: bool, userns: &Userns) -> String {
    match (macos, missing) {
        (true, true) => pick(
            "To repair it: `sandbox-exec` is part of macOS, in /usr/bin — put /usr/bin back in your \
             PATH.",
            "Pour le réparer : `sandbox-exec` fait partie de macOS, dans /usr/bin — remettez \
             /usr/bin dans votre PATH.",
        )
        .to_owned(),
        (true, false) => pick(
            "To repair it: run `wzdr` from an ordinary Terminal, not from inside another sandbox \
             (`sandbox-exec` does not nest).",
            "Pour le réparer : lancez `wzdr` depuis un Terminal ordinaire, pas depuis un autre bac \
             à sable (`sandbox-exec` ne s'imbrique pas).",
        )
        .to_owned(),
        (false, true) => pick(
            "To repair it, install the package `bubblewrap`:\n    \
             sudo apt install bubblewrap      (Debian, Ubuntu)\n    \
             sudo dnf install bubblewrap      (Fedora)\n    \
             sudo pacman -S bubblewrap        (Arch)\n    \
             sudo zypper install bubblewrap   (openSUSE)",
            "Pour le réparer, installez le paquet `bubblewrap` :\n    \
             sudo apt install bubblewrap      (Debian, Ubuntu)\n    \
             sudo dnf install bubblewrap      (Fedora)\n    \
             sudo pacman -S bubblewrap        (Arch)\n    \
             sudo zypper install bubblewrap   (openSUSE)",
        )
        .to_owned(),
        (false, false) => refused(userns),
    }
}

/// The settings that are in the way, each with the command that lifts it; `sysctl --system` reads
/// the file again at each start.
fn refused(userns: &Userns) -> String {
    let mut settings = Vec::new();
    if userns.clone == Some(0) {
        settings.push("kernel.unprivileged_userns_clone=1");
    }
    if userns.max == Some(0) {
        settings.push("user.max_user_namespaces=15000");
    }
    if userns.apparmor == Some(1) {
        settings.push("kernel.apparmor_restrict_unprivileged_userns=0");
    }
    if settings.is_empty() {
        return pick(
            "To repair it: something refuses bubblewrap its user namespaces, and no kernel setting \
             (`sysctl`) this tool knows says so. In a container or a virtual machine, allow them on \
             its host; else look at `sudo dmesg` right after `wzdr doctor`.",
            "Pour le réparer : quelque chose refuse à bubblewrap ses espaces de noms utilisateur, \
             et aucun réglage du noyau (`sysctl`) connu de l'outil ne le dit. Dans un conteneur ou \
             une machine virtuelle, autorisez-les sur l'hôte ; sinon regardez `sudo dmesg` juste \
             après `wzdr doctor`.",
        )
        .to_owned();
    }
    let lines: Vec<String> = settings
        .iter()
        .map(|setting| {
            format!(
                "    echo '{setting}' | sudo tee -a /etc/sysctl.d/60-userns.conf && sudo sysctl -w {setting}"
            )
        })
        .collect();
    let mut text = tr!(
        "To repair it, the kernel must give bubblewrap its user namespaces:\n{}",
        "Pour le réparer, le noyau doit donner à bubblewrap ses espaces de noms utilisateur :\n{}",
        lines.join("\n")
    );
    if userns.apparmor == Some(1) {
        text.push('\n');
        text.push_str(pick(
            "The AppArmor setting lifts that restriction for every program; an AppArmor profile \
             that grants `userns` to `bwrap` alone is the narrower way.",
            "Le réglage AppArmor lève cette restriction pour tous les programmes ; un profil \
             AppArmor qui accorde `userns` au seul `bwrap` est la voie plus étroite.",
        ));
    }
    text
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_missing_program_is_installed_and_a_refused_one_is_allowed() {
        let none = Userns::default();
        assert!(words(false, true, &none).contains("apt install bubblewrap"));
        assert!(words(false, false, &none).contains("sysctl"));
        assert!(!words(false, false, &none).contains("apt install"));
        assert!(words(true, true, &none).contains("/usr/bin"));
        assert!(words(true, false, &none).contains("does not nest"));
        assert!(!words(true, false, &none).contains("bubblewrap"));
    }

    #[test]
    fn only_the_settings_in_the_way_are_named() {
        let folder = tempfile::tempdir().unwrap();
        let write = |name: &str, value: &str| {
            let path = folder.path().join(name);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, value).unwrap();
        };
        write("kernel/apparmor_restrict_unprivileged_userns", "1\n");
        write("user/max_user_namespaces", "62000\n");
        let said = words(false, false, &Userns::read(folder.path()));
        assert!(said.contains("sudo sysctl -w kernel.apparmor_restrict_unprivileged_userns=0"));
        assert!(said.contains("AppArmor profile"), "{said}");
        assert!(!said.contains("max_user_namespaces") && !said.contains("userns_clone"), "{said}");

        write("kernel/apparmor_restrict_unprivileged_userns", "0\n");
        write("kernel/unprivileged_userns_clone", "0\n");
        write("user/max_user_namespaces", "0\n");
        let said = words(false, false, &Userns::read(folder.path()));
        assert!(said.contains("kernel.unprivileged_userns_clone=1"), "{said}");
        assert!(said.contains("user.max_user_namespaces=15000"), "{said}");
        assert!(!said.contains("apparmor"), "{said}");
    }
}
