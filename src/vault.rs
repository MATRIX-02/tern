//! The env vault: every project's variables per env, encrypted at rest with Windows DPAPI.
//! Only this Windows account on this PC can open it.
use anyhow::{Context, Result, bail};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::Path;
use windows_sys::Win32::Foundation::LocalFree;
use windows_sys::Win32::Security::Cryptography::{CRYPT_INTEGER_BLOB, CRYPTPROTECT_UI_FORBIDDEN, CryptProtectData, CryptUnprotectData};

#[derive(Serialize, Deserialize, Clone, PartialEq, Default)]
pub struct Var {
    pub key: String,
    /// Exactly as written after `=`, quotes included.
    pub value: String,
}

/// Env name -> variables, for one project.
pub type EnvSets = BTreeMap<String, Vec<Var>>;

#[derive(Serialize, Deserialize, Clone, PartialEq, Default)]
#[serde(default)]
pub struct Vault {
    /// Keyed by `Project::id`.
    pub projects: BTreeMap<String, EnvSets>,
}

impl Vault {
    /// A missing vault is an empty one; an unreadable vault is an error and must not be saved over.
    pub fn load(path: &Path) -> Result<Self> {
        let bytes = match std::fs::read(path) {
            Ok(b) => b,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Self::default()),
            Err(e) => return Err(e).with_context(|| format!("reading {}", path.display())),
        };
        let plain = unprotect(&bytes).with_context(|| format!("opening {}", path.display()))?;
        // Don't attach the parser's error: it can quote the decrypted text.
        let text = String::from_utf8(plain).ok().context("the env vault is damaged")?;
        toml::from_str(&text).ok().context("the env vault is damaged")
    }

    pub fn save(&self, path: &Path) -> Result<()> {
        let bytes = protect(toml::to_string(self)?.as_bytes())?;
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let tmp = path.with_extension("tmp~");
        std::fs::write(&tmp, bytes)?;
        if path.exists() {
            std::fs::copy(path, path.with_extension("bin.bak"))?;
        }
        std::fs::rename(&tmp, path)?;
        Ok(())
    }

    pub fn sets(&self, project_id: &str) -> Option<&EnvSets> {
        self.projects.get(project_id)
    }

    pub fn vars(&self, project_id: &str, env: &str) -> Option<&Vec<Var>> {
        self.projects.get(project_id)?.get(env)
    }

    pub fn set(&mut self, project_id: &str, env: &str, vars: Vec<Var>) {
        self.projects.entry(project_id.into()).or_default().insert(env.into(), vars);
    }

    pub fn rename_env(&mut self, old: &str, new: &str) {
        for sets in self.projects.values_mut() {
            if let Some(v) = sets.remove(old) {
                sets.insert(new.into(), v);
            }
        }
    }

    pub fn remove_env(&mut self, env: &str) {
        for sets in self.projects.values_mut() {
            sets.remove(env);
        }
    }
}

pub fn protect(data: &[u8]) -> Result<Vec<u8>> {
    crypt(data, true)
}

pub fn unprotect(data: &[u8]) -> Result<Vec<u8>> {
    crypt(data, false)
}

fn crypt(data: &[u8], seal: bool) -> Result<Vec<u8>> {
    use std::ptr::{null, null_mut};
    let input = CRYPT_INTEGER_BLOB { cbData: u32::try_from(data.len())?, pbData: data.as_ptr() as *mut u8 };
    let mut out = CRYPT_INTEGER_BLOB { cbData: 0, pbData: null_mut() };
    let flags = CRYPTPROTECT_UI_FORBIDDEN;
    // SAFETY: `input` borrows `data` for the call and is only read; `out` is allocated by DPAPI,
    // copied, wiped and then released with LocalFree.
    unsafe {
        let ok = if seal {
            CryptProtectData(&input, null(), null(), null(), null(), flags, &mut out)
        } else {
            CryptUnprotectData(&input, null_mut(), null(), null(), null(), flags, &mut out)
        };
        if ok == 0 {
            let e = std::io::Error::last_os_error();
            if seal {
                bail!("Windows couldn't encrypt the data: {e}");
            }
            bail!("Windows couldn't decrypt it. It may be damaged, or from another PC or Windows account ({e})");
        }
        if out.pbData.is_null() {
            return Ok(vec![]);
        }
        let v = std::slice::from_raw_parts(out.pbData, out.cbData as usize).to_vec();
        std::ptr::write_bytes(out.pbData, 0, out.cbData as usize);
        LocalFree(out.pbData as _);
        Ok(v)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trips_encrypted_and_rejects_damage() {
        let dir = std::env::temp_dir().join(format!("tern-vault-{}", std::process::id()));
        let path = dir.join("vault.bin");
        assert!(Vault::load(&path).unwrap().projects.is_empty());

        let mut v = Vault::default();
        v.set("p", "staging", vec![Var { key: "TOKEN".into(), value: "\"hunter2\nline\"".into() }]);
        v.set("p", "empty", vec![]);
        v.save(&path).unwrap();
        assert!(!String::from_utf8_lossy(&std::fs::read(&path).unwrap()).contains("hunter2"));
        assert!(Vault::load(&path).unwrap() == v);

        v.rename_env("staging", "stage");
        v.save(&path).unwrap();
        assert!(Vault::load(&path).unwrap().vars("p", "stage").is_some());
        assert!(Vault::load(&path.with_extension("bin.bak")).unwrap().vars("p", "staging").is_some());

        let mut bytes = std::fs::read(&path).unwrap();
        let mid = bytes.len() / 2;
        bytes[mid] ^= 0xff;
        std::fs::write(&path, bytes).unwrap();
        assert!(Vault::load(&path).is_err());
        std::fs::remove_dir_all(dir).unwrap();
    }
}
