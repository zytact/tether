mod manifest;
mod policy;
mod sign;

use std::path::{Path, PathBuf};

use anyhow::bail;

const USAGE: &str = "\
usage: tether-release sign <bundle>...
       tether-release manifest <tag> <owner/repo> <bundle directory>";

fn main() -> anyhow::Result<()> {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    let arguments: Vec<&str> = arguments.iter().map(String::as_str).collect();
    match arguments[..] {
        ["sign", ref bundles @ ..] if !bundles.is_empty() => {
            sign::sign_bundles(&bundles.iter().map(PathBuf::from).collect::<Vec<_>>())
        }
        ["manifest", tag, repository, directory] => {
            manifest::write_manifest(tag.parse::<Tag>()?.0, repository, Path::new(directory))
        }
        _ => bail!(USAGE),
    }
}

struct Tag(tether_core::version::Version);

impl std::str::FromStr for Tag {
    type Err = anyhow::Error;

    fn from_str(tag: &str) -> anyhow::Result<Self> {
        match tag.strip_prefix('v') {
            Some(version) => Ok(Self(version.parse()?)),
            None => bail!("the tag {tag} does not start with v"),
        }
    }
}
