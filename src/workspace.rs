use std::{
    env,
    fs::{self, File, OpenOptions},
    io::{self, Write},
    path::{Path, PathBuf},
};

use base64::{Engine, engine::general_purpose::STANDARD};
use fs2::FileExt;
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use thiserror::Error;

use crate::model::{MAX_DEPTH, State};

pub const WORKSPACE_FORMAT: &str = "relay-dpapi";

#[derive(Debug, Error)]
pub enum Error {
    #[error("{0}")]
    Invalid(String),
    #[error(transparent)]
    Io(#[from] io::Error),
    #[error(transparent)]
    Json(#[from] serde_json::Error),
    #[error("Invalid protected workspace: {0}")]
    Base64(#[from] base64::DecodeError),
}

#[derive(Deserialize, Serialize)]
struct Envelope {
    format: String,
    data: String,
}

pub struct Workspace {
    pub state: State,
    path: PathBuf,
    _lock: File,
}

impl Workspace {
    pub fn open_default() -> Result<Self, Error> {
        let local = env::var_os("LOCALAPPDATA")
            .filter(|value| !value.is_empty())
            .ok_or_else(|| {
                Error::Invalid("Windows did not provide a local application data folder.".into())
            })?;
        Self::open(&PathBuf::from(local).join("RelayHTTP"))
    }

    pub fn open(directory: &Path) -> Result<Self, Error> {
        fs::create_dir_all(directory)?;
        let path = directory.join("workspace.json");
        let lock = OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .open(directory.join("workspace.lock"))?;
        FileExt::try_lock_exclusive(&lock)
            .map_err(|error| Error::Invalid(format!("Could not lock the Rota workspace. Close any other Rota window and try again. {error}")))?;
        let state = match fs::read(&path) {
            Ok(data) => {
                let data = data.strip_prefix(b"\xef\xbb\xbf").unwrap_or(&data);
                if let Ok(envelope) = serde_json::from_slice::<Envelope>(data) {
                    if envelope.format != WORKSPACE_FORMAT {
                        return Err(Error::Invalid("Unsupported workspace format.".into()));
                    }
                    let raw = protect(&STANDARD.decode(envelope.data)?, true)?;
                    parse(&raw)?
                } else {
                    parse(data)?
                }
            }
            Err(error) if error.kind() == io::ErrorKind::NotFound => State::initial(),
            Err(error) => return Err(error.into()),
        };
        State::validate(&state, false).map_err(Error::Invalid)?;
        if let Some(proxy) = &state.proxy {
            crate::request::configured_proxy(proxy)
                .map_err(|error| Error::Invalid(error.to_string()))?;
        }
        Ok(Self {
            state,
            path,
            _lock: lock,
        })
    }

    pub fn save(&self) -> Result<(), Error> {
        self.state.validate(false).map_err(Error::Invalid)?;
        let raw = serde_json::to_vec(&self.state)?;
        let raw = if cfg!(windows) {
            serde_json::to_vec(&Envelope {
                format: WORKSPACE_FORMAT.into(),
                data: STANDARD.encode(protect(&raw, false)?),
            })?
        } else {
            raw
        };
        write_atomic(&self.path, &raw)
    }
}

pub fn write_atomic(path: &Path, data: &[u8]) -> Result<(), Error> {
    let dir = path
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    let mut temporary = tempfile::NamedTempFile::new_in(dir)?;
    temporary.write_all(data)?;
    temporary.as_file().sync_all()?;
    temporary.persist(path).map_err(|error| error.error)?;
    Ok(())
}

pub(crate) fn parse<T: DeserializeOwned>(data: &[u8]) -> Result<T, Error> {
    // A folder consumes two JSON levels. Bound the raw structure before deserializing it.
    let mut quoted = false;
    let mut escaped = false;
    let mut depth: usize = 0;
    for &byte in data {
        if quoted {
            if escaped {
                escaped = false;
            } else if byte == b'\\' {
                escaped = true;
            } else if byte == b'"' {
                quoted = false;
            }
        } else {
            match byte {
                b'"' => quoted = true,
                b'[' | b'{' => {
                    depth += 1;
                    if depth > MAX_DEPTH * 2 + 10 {
                        return Err(Error::Invalid(
                            "The JSON structure is nested too deeply.".into(),
                        ));
                    }
                }
                b']' | b'}' => depth = depth.saturating_sub(1),
                _ => {}
            }
        }
    }
    let mut deserializer =
        serde_json::Deserializer::from_slice(data.strip_prefix(b"\xef\xbb\xbf").unwrap_or(data));
    deserializer.disable_recursion_limit();
    let result = T::deserialize(&mut deserializer)?;
    deserializer.end()?;
    Ok(result)
}

#[cfg(windows)]
fn protect(input: &[u8], decrypt: bool) -> Result<Vec<u8>, Error> {
    use std::{
        ptr::{null, null_mut},
        slice,
    };
    use windows_sys::Win32::{
        Foundation::LocalFree,
        Security::Cryptography::{
            CRYPT_INTEGER_BLOB, CRYPTPROTECT_UI_FORBIDDEN, CryptProtectData, CryptUnprotectData,
        },
    };

    let input = CRYPT_INTEGER_BLOB {
        cbData: input
            .len()
            .try_into()
            .map_err(|_| Error::Invalid("The workspace is too large.".into()))?,
        pbData: input.as_ptr().cast_mut(),
    };
    let mut output = CRYPT_INTEGER_BLOB {
        cbData: 0,
        pbData: null_mut(),
    };
    // DPAPI reads input and returns a buffer owned by LocalFree on success.
    unsafe {
        let ok = if decrypt {
            CryptUnprotectData(
                &input,
                null_mut(),
                null(),
                null_mut(),
                null_mut(),
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut output,
            )
        } else {
            CryptProtectData(
                &input,
                null(),
                null(),
                null_mut(),
                null_mut(),
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut output,
            )
        };
        if ok == 0 {
            return Err(io::Error::last_os_error().into());
        }
        let data = if output.cbData == 0 {
            Vec::new()
        } else {
            slice::from_raw_parts(output.pbData, output.cbData as usize).to_vec()
        };
        LocalFree(output.pbData.cast());
        Ok(data)
    }
}

#[cfg(not(windows))]
fn protect(_input: &[u8], _decrypt: bool) -> Result<Vec<u8>, Error> {
    Err(Error::Invalid(
        "Open this workspace with the Windows account that created it.".into(),
    ))
}
