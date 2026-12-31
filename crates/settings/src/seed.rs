use base64::{Engine as _, engine::general_purpose::URL_SAFE_NO_PAD};
use flate2::{Compression, write::GzEncoder};
use laks_common::Version;
use laks_domain::NormalizedName;
use sha2::{Digest, Sha256};
use std::collections::HashSet;
use std::io::{Cursor, Write};
use std::path::{Path, PathBuf};
use tar::{Builder as TarBuilder, Header as TarHeader};
use zip::ZipWriter;
use zip::write::SimpleFileOptions;

const PACKAGE_SOURCE: &[u8] = b"def hello():\n    return 'Hello from Rust-generated wheel!'\n";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Package {
    pub name: NormalizedName,
    pub version: Version,
    pub requires_python: String,
    pub platforms: Vec<String>,
    pub summary: String,
    pub description: String,
    pub keywords: String,
    pub home_page: String,
    pub download_url: String,
    pub author: String,
    pub author_email: String,
    pub license: String,
}

impl Package {
    #[expect(clippy::expect_used, reason = "the sample version is a valid constant")]
    pub fn sample() -> Self {
        Self {
            name: NormalizedName::from_unchecked("lorem"),
            version: Version::new("0.1.0").expect("sample version is valid"),
            requires_python: "3.10".to_owned(),
            platforms: vec!["Linux".to_owned()],
            summary: "A sample package".to_owned(),
            description: "A sample package description".to_owned(),
            keywords: "sample, package".to_owned(),
            home_page: "https://example.invalid/lorem".to_owned(),
            download_url: "https://example.invalid/lorem/download".to_owned(),
            author: "Example Author".to_owned(),
            author_email: "author@example.invalid".to_owned(),
            license: "MIT".to_owned(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GeneratedWheel {
    pub name: NormalizedName,
    pub filename: String,
    pub version: Version,
    pub requires_python: String,
    pub summary: String,
    pub description: String,
    pub author: String,
    pub author_email: String,
    pub license: String,
    pub download_count: i64,
    pub sha256_hash: String,
    pub file_path: String,
    pub path: PathBuf,
    pub source_dist: GeneratedSourceDist,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GeneratedSourceDist {
    pub name: NormalizedName,
    pub filename: String,
    pub version: Version,
    pub requires_python: String,
    pub summary: String,
    pub description: String,
    pub author: String,
    pub author_email: String,
    pub license: String,
    pub download_count: i64,
    pub sha256_hash: String,
    pub file_path: String,
    pub path: PathBuf,
}

pub fn generate_wheel(package: &Package) -> zip::result::ZipResult<Vec<u8>> {
    let dist_info = format!("{}-{}.dist-info", package.name, package.version);

    let mut buffer = Cursor::new(Vec::new());
    let mut zip = ZipWriter::new(&mut buffer);
    let options = SimpleFileOptions::default();

    let mut records = Vec::new();

    // Helper closure to write a file, compute its SHA-256 + size, and log it for RECORD
    let mut add_file = |path: &str, content: &[u8]| -> std::io::Result<()> {
        zip.start_file(path, options)?;
        zip.write_all(content)?;

        let hash = Sha256::digest(content);
        let b64_hash = URL_SAFE_NO_PAD.encode(hash);
        records.push(format!("{},sha256={},{}", path, b64_hash, content.len()));
        Ok(())
    };

    // Package source code
    let module_name = package.name.replace('-', "_");
    add_file(&format!("{module_name}/__init__.py"), PACKAGE_SOURCE)?;

    // METADATA
    let metadata = package_metadata(package);
    add_file(&format!("{}/METADATA", dist_info), metadata.as_bytes())?;

    // WHEEL specification
    let wheel_spec = "Wheel-Version: 1.0\nGenerator: custom-rust-builder\nRoot-Is-Purelib: true\nTag: py3-none-any\n";
    add_file(&format!("{}/WHEEL", dist_info), wheel_spec.as_bytes())?;

    // RECORD (lists all files; RECORD itself has an empty hash and size)
    let record_path = format!("{}/RECORD", dist_info);
    records.push(format!("{},,", record_path));
    let record_content = records.join("\n") + "\n";

    zip.start_file(&record_path, options)?;
    zip.write_all(record_content.as_bytes())?;

    zip.finish()?;
    Ok(buffer.into_inner())
}

fn package_metadata(package: &Package) -> String {
    let requires_python = requires_python_specifier(package);
    let platforms = package
        .platforms
        .iter()
        .map(|platform| format!("Platform: {platform}\n"))
        .collect::<String>();
    format!(
        "Metadata-Version: 2.1\nName: {}\nVersion: {}\nRequires-Python: {}\n\
         {platforms}Summary: {}\nKeywords: {}\nHome-page: {}\n\
         Download-URL: {}\nAuthor: {}\nAuthor-email: {}\nLicense: {}\n\
         Description-Content-Type: text/markdown\n\n{}\n",
        package.name,
        package.version,
        requires_python,
        package.summary,
        package.keywords,
        package.home_page,
        package.download_url,
        package.author,
        package.author_email,
        package.license,
        package.description
    )
}

fn requires_python_specifier(package: &Package) -> String {
    format!(">={}", package.requires_python)
}

pub fn generate_wheel_file(
    output_dir: impl AsRef<Path>,
    package: Package,
) -> std::io::Result<GeneratedWheel> {
    let source_dist = generate_source_dist_file(output_dir.as_ref(), &package)?;
    let wheel_bytes =
        generate_wheel(&package).map_err(|error| std::io::Error::other(error.to_string()))?;
    let filename = format!("{}-{}-py3-none-any.whl", package.name, package.version);
    let file_path = format!("{}/{}", package.name, filename);
    let path = output_dir.as_ref().join(&file_path);

    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    std::fs::write(&path, &wheel_bytes)?;

    let sha256_hash = hex::encode(Sha256::digest(wheel_bytes));
    let requires_python = requires_python_specifier(&package);
    Ok(GeneratedWheel {
        name: package.name,
        filename,
        version: package.version,
        requires_python,
        summary: package.summary,
        description: package.description,
        author: package.author,
        author_email: package.author_email,
        license: package.license,
        download_count: rand::random_range(1..=1_000),
        sha256_hash,
        file_path,
        path,
        source_dist,
    })
}

fn generate_source_dist_file(
    output_dir: impl AsRef<Path>,
    package: &Package,
) -> std::io::Result<GeneratedSourceDist> {
    let source_root = format!("{}-{}", package.name, package.version);
    let metadata = package_metadata(package);
    let module_name = package.name.replace('-', "_");
    let encoder = GzEncoder::new(Vec::new(), Compression::default());
    let mut archive = TarBuilder::new(encoder);

    append_tar_file(
        &mut archive,
        &format!("{source_root}/PKG-INFO"),
        metadata.as_bytes(),
    )?;
    append_tar_file(
        &mut archive,
        &format!("{source_root}/README.md"),
        package.description.as_bytes(),
    )?;
    append_tar_file(
        &mut archive,
        &format!("{source_root}/{module_name}/__init__.py"),
        PACKAGE_SOURCE,
    )?;

    let source_bytes = archive.into_inner()?.finish()?;
    let filename = format!("{}-{}.tar.gz", package.name, package.version);
    let file_path = format!("{}/{}", package.name, filename);
    let path = output_dir.as_ref().join(&file_path);
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    std::fs::write(&path, &source_bytes)?;

    Ok(GeneratedSourceDist {
        name: package.name.clone(),
        filename,
        version: package.version.clone(),
        requires_python: requires_python_specifier(package),
        summary: package.summary.clone(),
        description: package.description.clone(),
        author: package.author.clone(),
        author_email: package.author_email.clone(),
        license: package.license.clone(),
        download_count: rand::random_range(1..=1_000),
        sha256_hash: hex::encode(Sha256::digest(source_bytes)),
        file_path,
        path,
    })
}

fn append_tar_file<W: Write>(
    archive: &mut TarBuilder<W>,
    path: &str,
    content: &[u8],
) -> std::io::Result<()> {
    let mut header = TarHeader::new_gnu();
    header.set_size(u64::try_from(content.len()).map_err(std::io::Error::other)?);
    header.set_mode(0o644);
    header.set_cksum();
    archive.append_data(&mut header, path, content)
}

pub fn generate_fake_wheels(
    output_dir: impl AsRef<Path>,
    count: usize,
) -> std::io::Result<Vec<GeneratedWheel>> {
    let mut wheels = Vec::with_capacity(count);
    let mut project_names = HashSet::with_capacity(count);

    for index in 0..count {
        let base_name = NormalizedName::new(
            petname::petname(rand::random_range(1..=3), "-").expect("should create a petname"),
        )
        .expect("should create a valid normalized name");
        let mut name = base_name.clone();
        let mut suffix = 0;
        while !project_names.insert(name.clone()) {
            suffix += 1;
            name = NormalizedName::new(format!("{base_name}-{index}-{suffix}"))
                .expect("should create a valid normalized name");
        }

        let requires_python = format!("3.{}", rand::random_range(10..=15));
        let version_count = rand::random_range(1..=5);
        let platform = seed_value(&["Linux", "Windows", "macOS", "POSIX", "Any"], index);
        let summary = seed_value(
            &[
                "A sample utility package",
                "An example package for registry testing",
                "A generated developer example",
                "A sample application package",
                "A registry demonstration package",
            ],
            index,
        );
        let description = seed_value(
            &[
                "Explore a generated utility package in your registry.",
                "Use this example to try a Python package publishing workflow.",
                "Inspect sample package metadata and distribution files.",
                "Try installing a generated package from a private index.",
                "Explore releases and package details with sample data.",
            ],
            index,
        );
        let keywords = seed_value(
            &[
                "utilities, tooling, generated",
                "data, processing, sample",
                "development, helpers, tools",
                "components, application, reusable",
                "testing, registry, example",
            ],
            index,
        );
        let author = seed_value(
            &[
                "Alex Rivera",
                "Morgan Chen",
                "Sam Taylor",
                "Jordan Lee",
                "Casey Patel",
            ],
            index,
        );
        let license = seed_value(
            &[
                "MIT",
                "Apache-2.0",
                "BSD-3-Clause",
                "GPL-3.0-or-later",
                "ISC",
            ],
            index,
        );
        let home_page = format!("https://example.invalid/projects/{name}");
        let download_url = format!("https://downloads.example.invalid/{name}");
        let author_email = format!(
            "{}@example.invalid",
            author.to_lowercase().replace(' ', ".")
        );

        for version in 1..=version_count {
            let version = format!("0.{version}.0");
            let module_name = name.replace('-', "_");
            let readme = format!(
                r#"# {name}

{description} This package is generated by Laks for demonstration and testing;
it is not intended for production use.

## Requirements

- Python {requires_python} or newer.
- A Python package installer configured to use your Laks registry.

## Installation

Install this release from your configured registry:

```sh
python -m pip install {name}=={version}
```

## Quick start

Import the example function and print its greeting:

```python
from {module_name} import hello

print(hello())
```

The function returns `Hello from Rust-generated wheel!`.

## About this example

This package contains only the `hello()` example function. Its project name,
release metadata, and download counts are generated sample data. The registry
provides a wheel and a source archive for inspecting or testing package workflows.
"#
            );
            let package = Package {
                name: name.clone(),
                version: Version::new(&version).map_err(std::io::Error::other)?,
                requires_python: requires_python.clone(),
                platforms: vec![platform.to_owned()],
                summary: format!("{summary}: {name}"),
                description: readme,
                keywords: keywords.to_owned(),
                home_page: home_page.clone(),
                download_url: format!("{download_url}/{}", version),
                author: author.to_owned(),
                author_email: author_email.clone(),
                license: license.to_owned(),
            };
            wheels.push(generate_wheel_file(output_dir.as_ref(), package)?);
        }
    }

    Ok(wheels)
}

fn seed_value(values: &[&'static str], index: usize) -> &'static str {
    values
        .iter()
        .cycle()
        .nth(index % values.len())
        .copied()
        .unwrap_or("Generated package")
}

#[cfg(test)]
mod tests {
    use super::*;
    use flate2::read::GzDecoder;
    use std::io::Read;
    use tempfile::tempdir;
    use zip::ZipArchive;

    fn read_wheel_metadata(wheel: &GeneratedWheel) -> String {
        let content = std::fs::read(&wheel.path).unwrap();
        let mut archive = ZipArchive::new(Cursor::new(content)).unwrap();
        let metadata_path = format!("{}-{}.dist-info/METADATA", wheel.name, wheel.version);
        let mut metadata_file = archive.by_name(&metadata_path).unwrap();
        let mut metadata = String::new();
        metadata_file.read_to_string(&mut metadata).unwrap();
        metadata
    }

    fn read_source_dist(source_dist: &GeneratedSourceDist) -> (String, String, String) {
        let file = std::fs::File::open(&source_dist.path).unwrap();
        let mut archive = tar::Archive::new(GzDecoder::new(file));
        let mut metadata = String::new();
        let mut source = String::new();
        let mut readme = String::new();

        for entry in archive.entries().unwrap() {
            let mut entry = entry.unwrap();
            let path = entry.path().unwrap().into_owned();
            if path.ends_with("PKG-INFO") {
                entry.read_to_string(&mut metadata).unwrap();
            } else if path.ends_with("__init__.py") {
                entry.read_to_string(&mut source).unwrap();
            } else if path.ends_with("README.md") {
                entry.read_to_string(&mut readme).unwrap();
            }
        }

        (metadata, source, readme)
    }

    #[test]
    fn test_generating_basic_wheel() {
        let result = generate_wheel(&Package::sample());
        assert!(result.unwrap().len() > 0);
    }

    #[test]
    fn test_generating_fake_wheels() {
        let directory = tempdir().unwrap();
        let wheels = generate_fake_wheels(directory.path(), 10).unwrap();

        let mut projects = std::collections::HashMap::new();
        let mut metadata_values = std::collections::HashMap::<&str, HashSet<String>>::new();
        for wheel in &wheels {
            assert!(wheel.path.is_file());
            assert!(wheel.file_path.ends_with(".whl"));
            assert!(!wheel.name.is_empty());
            let python_minor = wheel.requires_python.strip_prefix(">=3.").unwrap();
            assert!((10..=15).contains(&python_minor.parse::<u8>().unwrap()));
            let metadata = read_wheel_metadata(wheel);
            assert!(
                metadata
                    .lines()
                    .any(|line| line == format!("Requires-Python: {}", wheel.requires_python))
            );
            let project_versions = projects
                .entry(&wheel.name)
                .or_insert_with(|| (wheel.requires_python.clone(), Vec::new()));
            assert_eq!(project_versions.0, wheel.requires_python);
            project_versions.1.push(wheel.version.to_string());

            let source_dist = &wheel.source_dist;
            assert!(source_dist.path.is_file());
            assert!(source_dist.filename.ends_with(".tar.gz"));
            assert!(source_dist.file_path.ends_with(".tar.gz"));
            assert_eq!(source_dist.name, wheel.name);
            assert_eq!(source_dist.version, wheel.version);
            assert_eq!(source_dist.requires_python, wheel.requires_python);
            assert!((1..=1_000).contains(&wheel.download_count));
            assert!((1..=1_000).contains(&source_dist.download_count));
            let (source_metadata, source_code, readme) = read_source_dist(source_dist);
            assert_eq!(source_metadata, metadata);
            assert_eq!(source_code.as_bytes(), PACKAGE_SOURCE);
            assert_eq!(readme, wheel.description);
            let (headers, body) = metadata.split_once("\n\n").unwrap();
            assert!(headers.contains("Description-Content-Type: text/markdown"));
            assert_eq!(body.trim_end(), readme.trim_end());
            assert!(readme.contains(&format!("# {}", wheel.name)));
            assert!(readme.contains(&format!(
                "python -m pip install {}=={}",
                wheel.name, wheel.version
            )));
            assert!(readme.contains(&format!(
                "from {} import hello",
                wheel.name.replace('-', "_")
            )));
            assert!(readme.contains("Hello from Rust-generated wheel!"));
            metadata_values
                .entry("Description")
                .or_default()
                .insert(readme);

            for field in [
                "Platform",
                "Summary",
                "Keywords",
                "Home-page",
                "Download-URL",
                "Author",
                "Author-email",
                "License",
            ] {
                if let Some(value) = metadata
                    .lines()
                    .find_map(|line| line.strip_prefix(&format!("{field}: ")))
                {
                    metadata_values
                        .entry(field)
                        .or_default()
                        .insert(value.to_owned());
                }
            }
        }

        assert_eq!(projects.len(), 10);
        for (_, versions) in projects.values() {
            assert!((1..=5).contains(&versions.len()));
            assert_eq!(
                versions.len(),
                versions.iter().collect::<HashSet<_>>().len()
            );
            assert!(versions.iter().all(|version| {
                let minor = version
                    .strip_prefix("0.")
                    .and_then(|version| version.strip_suffix(".0"))
                    .and_then(|minor| minor.parse::<u8>().ok());
                minor.is_some_and(|minor| (1..=5).contains(&minor))
            }));
        }

        for field in [
            "Platform",
            "Summary",
            "Description",
            "Keywords",
            "Home-page",
            "Download-URL",
            "Author",
            "Author-email",
            "License",
        ] {
            assert!(
                metadata_values
                    .get(field)
                    .is_some_and(|values| values.len() > 1),
                "expected multiple seeded values for {field}"
            );
        }
    }
}
