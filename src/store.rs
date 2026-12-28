//! Où la progression est gardée : un fichier sur l'ordinateur, la mémoire du
//! site dans un navigateur.

#[cfg(not(target_arch = "wasm32"))]
mod place {
    use std::path::{Path, PathBuf};

    fn base() -> PathBuf {
        let var = |n: &str| std::env::var_os(n).map(PathBuf::from).filter(|p| p.is_absolute());
        let found = if cfg!(windows) {
            var("APPDATA")
        } else {
            var("XDG_DATA_HOME").or_else(|| var("HOME").map(|h| h.join(".local/share")))
        };
        found.unwrap_or_else(|| PathBuf::from("."))
    }

    pub fn read(name: &str) -> Option<String> {
        read_in(&base(), name)
    }
    pub fn write(name: &str, text: &str) -> Result<(), String> {
        write_in(&base(), name, text)
    }

    pub fn read_in(base: &Path, name: &str) -> Option<String> {
        let file = format!("{name}.json");
        // Le jeu s'appelait « Patience » : sa progression est reprise.
        ["salicoque", "patience"].iter().find_map(|d| std::fs::read_to_string(base.join(d).join(&file)).ok())
    }

    pub fn write_in(base: &Path, name: &str, text: &str) -> Result<(), String> {
        let run = || {
            let d = base.join("salicoque");
            std::fs::create_dir_all(&d)?;
            // Écriture à côté puis échange : jamais de fichier à moitié écrit.
            let tmp = d.join(format!("{name}.json.tmp"));
            std::fs::write(&tmp, text)?;
            std::fs::rename(tmp, d.join(format!("{name}.json")))
        };
        run().map_err(|e: std::io::Error| e.to_string())
    }
}

#[cfg(target_arch = "wasm32")]
mod place {
    fn storage() -> Option<web_sys::Storage> {
        web_sys::window()?.local_storage().ok()?
    }
    pub fn read(name: &str) -> Option<String> {
        storage()?.get_item(&format!("salicoque-{name}")).ok()?
    }
    pub fn write(name: &str, text: &str) -> Result<(), String> {
        let s = storage().ok_or("le navigateur bloque la mémoire du site")?;
        s.set_item(&format!("salicoque-{name}"), text).map_err(|_| "la mémoire du site est pleine".into())
    }
}

pub use place::{read, write};

#[cfg(test)]
mod tests {
    use super::place::{read_in, write_in};

    /// L'ancienne progression est reprise, puis laissée intacte.
    #[test]
    fn reprise_de_patience() {
        let b = std::env::temp_dir().join(format!("salicoque-essai-{}", std::process::id()));
        std::fs::create_dir_all(b.join("patience")).unwrap();
        std::fs::write(b.join("patience/profil.json"), "ancien").unwrap();
        assert_eq!(read_in(&b, "profil").as_deref(), Some("ancien"));
        write_in(&b, "profil", "nouveau").unwrap();
        assert_eq!(read_in(&b, "profil").as_deref(), Some("nouveau"));
        assert_eq!(std::fs::read_to_string(b.join("patience/profil.json")).unwrap(), "ancien");
        std::fs::remove_dir_all(b).unwrap();
    }
}
