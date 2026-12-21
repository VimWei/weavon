use std::path::{Path, PathBuf};

use weavon::ast::MetaValue;
use weavon::shared::stringify_meta;
use weavon::{CompatMode, Context};

use crate::settings::{Settings, VarJson, VarValue};

pub(crate) fn local_candidates(name: &str, resource_path: &[weavon::ast::Text]) -> Vec<PathBuf> {
    let local = |url| weavon::local_resource(url, CompatMode::Native);
    let without_suffix = name.split(['?', '#']).next().unwrap_or(name);
    let (whole, part) = (local(name), local(without_suffix));
    let names = [
        name,
        whole.path().unwrap_or(name),
        part.path().unwrap_or(name),
    ];
    let mut paths: Vec<PathBuf> = names.iter().map(PathBuf::from).collect();
    for folder in resource_path {
        for name in names {
            paths.push(Path::new(&**folder).join(name));
        }
    }
    paths
}

pub(crate) fn build_read_policy(
    settings: &Settings,
    roots: &[impl AsRef<Path>],
    context: &Context,
) -> weavon::CapabilityPolicy {
    let state = &context.state;
    let mut policy = weavon::CapabilityPolicy::deny_all();
    for root in roots {
        policy
            .read_roots
            .push(root.as_ref().to_string_lossy().into_owned());
    }
    for folder in state.user_data_dir.iter().chain(&state.data_dirs) {
        if !folder.is_empty() {
            policy.read_roots.push(folder.to_string());
        }
    }
    let mut allow = |name: &str| {
        for path in local_candidates(name, &state.resource_path) {
            if path.is_file() {
                let path = path.to_string_lossy().into_owned();
                policy.allowed_read_files.insert(path);
            }
        }
    };
    let styles = settings
        .csl
        .iter()
        .map(|csl| weavon_citeproc::style_file_name(csl));
    for name in settings.css.iter().chain(&settings.epub_fonts) {
        allow(name);
    }
    for name in settings.bibliography.iter().cloned().chain(styles) {
        allow(&name);
    }
    for name in [
        &settings.reference_doc,
        &settings.epub_cover_image,
        &settings.epub_metadata,
        &settings.citation_abbreviations,
    ] {
        allow(name.as_deref().unwrap_or_default());
    }
    for (_, value) in &settings.metadata {
        let values = match value {
            MetaValue::MetaList(items) => items.as_slice(),
            value => std::slice::from_ref(value),
        };
        for value in values {
            allow(&stringify_meta(value));
        }
    }
    for (_, value) in &settings.variables {
        let values = match value {
            VarValue::Text(text) => {
                allow(text);
                continue;
            }
            VarValue::Json(VarJson::Array(items)) => items.as_slice(),
            VarValue::Json(value) => std::slice::from_ref(value),
        };
        for value in values {
            if let VarJson::String(text) = value {
                allow(text);
            }
        }
    }
    policy
}
