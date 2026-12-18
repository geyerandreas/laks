use flate2::read::GzDecoder;
use std::{
    fmt::{self},
    io::{BufReader, Cursor, Read, Seek},
    path::Path,
    str::FromStr,
};
use zip::ZipArchive;

use crate::pkginfo::{error::Error, metadata::Metadata};

/// Python package distribution type
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DistributionType {
    /// Source distribution
    SDist,
    /// Binary distribution egg format
    Egg,
    /// Binary distribution wheel format
    Wheel,
}

enum SDistType {
    Zip,
    GzTar,
}

pub struct Distribution {
    dist_type: DistributionType,
    metadata: Metadata,
    python_version: String,
}

impl fmt::Display for DistributionType {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            DistributionType::SDist => write!(f, "sdist"),
            DistributionType::Egg => write!(f, "bdist_egg"),
            DistributionType::Wheel => write!(f, "bdist_wheel"),
        }
    }
}

impl FromStr for SDistType {
    type Err = Error;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        let dist_type = match s {
            "zip" => SDistType::Zip,
            "gz" | "tgz" => SDistType::GzTar,
            _ => return Err(Error::UnknownDistributionType),
        };
        Ok(dist_type)
    }
}

impl Distribution {
    pub fn new(path: impl AsRef<Path>) -> Result<Self, Error> {
        let path = path.as_ref();
        let ext = path
            .extension()
            .and_then(|ext| ext.to_str())
            .ok_or(Error::UnknownDistributionType)?;

        Ok(if let Ok(sdist_type) = ext.parse() {
            Self {
                dist_type: DistributionType::SDist,
                metadata: Self::parse_sdist_file(path, sdist_type)?,
                python_version: "source".to_string(),
            }
        } else {
            match ext {
                "egg" => {
                    let parts: Vec<&str> = path
                        .file_stem()
                        .unwrap()
                        .to_str()
                        .unwrap()
                        .split("-")
                        .collect();
                    let python_version = match parts.as_slice() {
                        [_name, _version, py_ver] => py_ver,
                        _ => "any",
                    };
                    Self {
                        dist_type: DistributionType::Egg,
                        metadata: Self::parse_zip_file(path, "EGG-INFO/PKG-INFO")?,
                        python_version: python_version.to_string(),
                    }
                }
                "whl" => {
                    let parts: Vec<&str> = path
                        .file_stem()
                        .unwrap()
                        .to_str()
                        .unwrap()
                        .split('-')
                        .collect();
                    let python_version = match parts.as_slice() {
                        [_name, _version, py_ver, _abi_tag, _plat_tag] => py_ver,
                        _ => "any",
                    };
                    Self {
                        dist_type: DistributionType::Wheel,
                        metadata: Self::parse_zip_file(path, ".dist-info/METADATA")?,
                        python_version: python_version.to_string(),
                    }
                }
                _ => return Err(Error::UnknownDistributionType),
            }
        })
    }

    /// Extracts the Core Metadata payload embedded in a distribution archive.
    ///
    /// # Errors
    ///
    /// Returns an error if the archive is invalid or does not contain a single
    /// metadata file.
    pub fn core_metadata(path: impl AsRef<Path>, content: &[u8]) -> Result<Vec<u8>, Error> {
        let path = path.as_ref();
        let ext = path
            .extension()
            .and_then(|ext| ext.to_str())
            .ok_or(Error::UnknownDistributionType)?;

        if ext == "gz" || ext == "tgz" {
            let mut archive = tar::Archive::new(GzDecoder::new(Cursor::new(content)));
            let entry = archive
                .entries()?
                .find_map(|entry| match entry {
                    Ok(entry) => match entry.path() {
                        Ok(path) if path.ends_with("PKG-INFO") => Some(Ok(entry)),
                        Ok(_) => None,
                        Err(error) => Some(Err(Error::from(error))),
                    },
                    Err(error) => Some(Err(Error::from(error))),
                })
                .transpose()?
                .ok_or(Error::MetadataNotFound)?;
            let mut bytes = Vec::new();
            entry.take(10_485_761).read_to_end(&mut bytes)?;
            if bytes.len() > 10_485_760 {
                return Err(Error::MetadataNotFound);
            }
            return Ok(bytes);
        }

        let suffix = match ext {
            "zip" => "PKG-INFO",
            "whl" => ".dist-info/METADATA",
            "egg" => "EGG-INFO/PKG-INFO",
            _ => return Err(Error::UnknownDistributionType),
        };
        let mut archive = ZipArchive::new(Cursor::new(content))?;
        let file_names = archive
            .file_names()
            .map(|name| name.map(std::borrow::Cow::into_owned))
            .collect::<Result<Vec<_>, _>>()?;
        let metadata_files = file_names
            .into_iter()
            .filter(|name| name.ends_with(suffix))
            .collect::<Vec<_>>();
        let [metadata_file] = metadata_files.as_slice() else {
            return Err(Error::MetadataNotFound);
        };
        let mut bytes = Vec::new();
        archive
            .by_name(metadata_file.as_str())?
            .take(10_485_761)
            .read_to_end(&mut bytes)?;
        if bytes.len() > 10_485_760 {
            return Err(Error::MetadataNotFound);
        }
        Ok(bytes)
    }

    /// Parse a distribution from bytes using its filename to identify the format.
    pub fn from_bytes(path: impl AsRef<Path>, content: &[u8]) -> Result<Self, Error> {
        let path = path.as_ref();
        let ext = path
            .extension()
            .and_then(|ext| ext.to_str())
            .ok_or(Error::UnknownDistributionType)?;

        Ok(if let Ok(sdist_type) = ext.parse() {
            Self {
                dist_type: DistributionType::SDist,
                metadata: Self::parse_sdist(content, sdist_type)?,
                python_version: "source".to_string(),
            }
        } else {
            match ext {
                "egg" => {
                    let parts: Vec<&str> = path
                        .file_stem()
                        .unwrap()
                        .to_str()
                        .unwrap()
                        .split("-")
                        .collect();
                    let python_version = match parts.as_slice() {
                        [_name, _version, py_ver] => py_ver,
                        _ => "any",
                    };
                    Self {
                        dist_type: DistributionType::Egg,
                        metadata: Self::parse_egg(content)?,
                        python_version: python_version.to_string(),
                    }
                }
                "whl" => {
                    let parts: Vec<&str> = path
                        .file_stem()
                        .unwrap()
                        .to_str()
                        .unwrap()
                        .split('-')
                        .collect();
                    let python_version = match parts.as_slice() {
                        [_name, _version, py_ver, _abi_tag, _plat_tag] => py_ver,
                        _ => "any",
                    };
                    Self {
                        dist_type: DistributionType::Wheel,
                        metadata: Self::parse_wheel(content)?,
                        python_version: python_version.to_string(),
                    }
                }
                _ => return Err(Error::UnknownDistributionType),
            }
        })
    }

    /// Returns distribution type
    pub fn r#type(&self) -> DistributionType {
        self.dist_type
    }

    /// Returns distribution metadata
    pub fn metadata(&self) -> &Metadata {
        &self.metadata
    }

    /// Returns the supported Python version tag
    ///
    /// For source distributions the version tag is always `source`
    pub fn python_version(&self) -> &str {
        &self.python_version
    }

    fn parse_sdist_file(path: &Path, sdist_type: SDistType) -> Result<Metadata, Error> {
        match sdist_type {
            SDistType::Zip => Self::parse_zip_file(path, "PKG-INFO"),
            SDistType::GzTar => {
                Self::parse_tar(GzDecoder::new(BufReader::new(fs_err::File::open(path)?)))
            }
        }
    }

    fn parse_sdist(content: &[u8], sdist_type: SDistType) -> Result<Metadata, Error> {
        match sdist_type {
            SDistType::Zip => Self::parse_zip(Cursor::new(content), "PKG-INFO"),
            SDistType::GzTar => Self::parse_tar(GzDecoder::new(Cursor::new(content))),
        }
    }

    fn parse_tar<R: Read>(reader: R) -> Result<Metadata, Error> {
        let mut reader = tar::Archive::new(reader);
        let metadata_file = reader
            .entries()?
            .map(|entry| -> Result<_, Error> {
                let entry = entry?;
                if entry.path()?.ends_with("PKG-INFO") {
                    Ok(Some(entry))
                } else {
                    Ok(None)
                }
            })
            .find_map(|x| x.transpose());
        if let Some(metadata_file) = metadata_file {
            let mut entry = metadata_file?;
            let mut buf = Vec::new();
            entry.read_to_end(&mut buf)?;
            Metadata::parse(&buf)
        } else {
            Err(Error::MetadataNotFound)
        }
    }

    fn parse_egg(content: &[u8]) -> Result<Metadata, Error> {
        Self::parse_zip(Cursor::new(content), "EGG-INFO/PKG-INFO")
    }

    fn parse_wheel(content: &[u8]) -> Result<Metadata, Error> {
        Self::parse_zip(Cursor::new(content), ".dist-info/METADATA")
    }

    fn parse_zip_file(path: &Path, metadata_file_suffix: &str) -> Result<Metadata, Error> {
        Self::parse_zip(
            BufReader::new(fs_err::File::open(path)?),
            metadata_file_suffix,
        )
    }

    fn parse_zip<R: Read + Seek>(reader: R, metadata_file_suffix: &str) -> Result<Metadata, Error> {
        let mut archive = ZipArchive::new(reader)?;
        let file_names = archive.file_names().collect::<Result<Vec<_>, _>>()?;
        let metadata_files: Vec<_> = file_names
            .iter()
            .filter(|name| name.ends_with(metadata_file_suffix))
            .map(ToString::to_string)
            .collect();
        match metadata_files.as_slice() {
            [] => Err(Error::MetadataNotFound),
            [metadata_file] => {
                let mut buf = Vec::new();
                archive.by_name(metadata_file)?.read_to_end(&mut buf)?;
                Metadata::parse(&buf)
            }
            [file1, file2]
                if file1.ends_with(".egg-info/PKG-INFO")
                    || file2.ends_with(".egg-info/PKG-INFO") =>
            {
                let mut buf = Vec::new();
                archive.by_name(file1)?.read_to_end(&mut buf)?;
                Metadata::parse(&buf)
            }
            _ => {
                let top_level_files: Vec<_> = metadata_files
                    .iter()
                    .filter(|f| {
                        let path = Path::new(f);
                        path.components().count() == 2
                    })
                    .collect();
                if top_level_files.len() == 1 {
                    let mut buf = Vec::new();
                    archive.by_name(top_level_files[0])?.read_to_end(&mut buf)?;
                    return Metadata::parse(&buf);
                }
                Err(Error::MultipleMetadataFiles(metadata_files))
            }
        }
    }
}
