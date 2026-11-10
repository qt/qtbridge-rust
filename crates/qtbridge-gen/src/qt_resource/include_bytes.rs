// Copyright (C) 2025 The Qt Company Ltd.
// SPDX-License-Identifier: LicenseRef-Qt-Commercial OR LGPL-3.0-only

use std::path::{Path, PathBuf};

use quote::quote;
use syn::spanned::Spanned;

/// Macro input, modeled after a `<file>` entry inside a `.qrc` `<qresource>`:
/// the path, then `prefix = "..."` and `alias = "..."` in any order, each
/// optional, with an optional trailing comma.
#[derive(Debug, PartialEq)]
struct Input {
    file: String,
    prefix: Option<String>,
    alias: Option<String>,
}

impl syn::parse::Parse for Input {
    fn parse(input: syn::parse::ParseStream) -> syn::Result<Self> {
        let file: syn::LitStr = input.parse()?;
        let mut prefix = None;
        let mut alias = None;

        while !input.is_empty() {
            input.parse::<syn::Token![,]>()?;
            if input.is_empty() {
                break;
            }
            if input.peek(syn::LitStr) {
                return Err(input.error("prefix and alias are named arguments: `prefix = \"...\"`, `alias = \"...\", `"));
            }
            let key: syn::Ident = input.parse()?;
            input.parse::<syn::Token![=]>()?;
            let value: syn::LitStr = input.parse()?;
            let slot = match key.to_string().as_str() {
                "prefix" => &mut prefix,
                "alias" => &mut alias,
                _ => {
                    return Err(syn::Error::new(
                        key.span(),
                        format!("unknown argument `{key}`, expected `prefix` or `alias`"),
                    ))
                }
            };
            if slot.is_some() {
                return Err(syn::Error::new(key.span(), format!("duplicate `{key}` argument")));
            }
            *slot = Some(value.value());
        }

        Ok(Self {
            file: file.value(),
            prefix,
            alias,
        })
    }
}

/// Splits `path` into segments, resolving `.` and `..` and collapsing
/// repeated separators. `..` segments that cannot be resolved are kept at the
/// front.
fn clean_path(path: &str) -> Vec<&str> {
    let mut segments: Vec<&str> = Vec::new();
    // \u{5c} used for backslash character to avoid problems with gerrit.
    for segment in path.split(['/', '\u{5c}']) {
        match segment {
            "" | "." => {}
            ".." if segments.last().is_some_and(|last| *last != "..") => {
                segments.pop();
            }
            _ => segments.push(segment),
        }
    }
    segments
}

/// Resource name of an entry, like rcc computes it for `<file>`: the alias
/// if given, otherwise the path as written, cleaned and with leading `../`
/// removed.
fn resource_name(file: &str, alias: Option<&str>) -> Vec<String> {
    clean_path(alias.unwrap_or(file))
        .into_iter()
        .skip_while(|segment| *segment == "..")
        .map(String::from)
        .collect()
}

/// Whether any segment of `relative_path` is a dotfile or dot directory.
fn is_hidden(relative_path: &str) -> bool {
    relative_path
        .split(['/', '\u{5c}'])
        .any(|segment| segment.starts_with('.') && segment != "." && segment != "..")
}

fn prefix_segments(prefix: &str) -> Result<Vec<String>, String> {
    let segments = clean_path(prefix);
    if segments.first() == Some(&"..") {
        return Err(format!(
            "include_bytes_qml! prefix '{prefix}' points outside the resource root."
        ));
    }
    Ok(segments.into_iter().map(String::from).collect())
}

pub fn include_bytes_qml(input: proc_macro2::TokenStream) -> proc_macro2::TokenStream {
    include_bytes_qml_impl(input).unwrap_or_else(syn::Error::into_compile_error)
}

pub fn include_bytes_qml_impl(
    input: proc_macro2::TokenStream,
) -> syn::Result<proc_macro2::TokenStream> {
    let input_span = input.span();

    let Input { file, prefix, alias } = syn::parse2(input)?;
    let prefix = prefix_segments(prefix.as_deref().unwrap_or_default())
        .map_err(|err| syn::Error::new(input_span, err))?;
    let name = resource_name(&file, alias.as_deref());

    // `local_file()` gives the on-disk path of the invoking source file, just
    // like the built-in `include_bytes!`. It requires a toolchain that exposes
    // the source location to procedural macros; if it doesn't, emit a clear
    // diagnostic instead of panicking.
    let Some(span_file) = input_span.local_file() else {
        return Err(syn::Error::new(
            input_span,
            "include_bytes_qml! could not determine the invoking source file path. \
             This requires a compiler/toolchain that exposes the on-disk source \
             location to procedural macros.",
        ));
    };

    // `local_file()` returns the call-site path relative to rustc's working
    // directory. As a proc-macro we run inside rustc, so `current_dir()` is
    // exactly that directory and is the correct anchor to join against.
    let span_file_path = if span_file.is_absolute() {
        span_file
    } else {
        match std::env::current_dir() {
            Ok(dir) => dir.join(&span_file),
            Err(err) => {
                return Err(syn::Error::new(
                    input_span,
                    format!(
                        "include_bytes_qml! failed to resolve the current directory.\nError: {err}"
                    ),
                ));
            }
        }
    };

    let span_file_dir = match span_file_path.parent() {
        Some(span_file_dir) => span_file_dir,
        None => return Err(syn::Error::new(input_span,
            format!("Failed to get parent dir for {}", span_file_path.display()))),
    };

    let include_path = span_file_dir.join(&file);

    let files: Vec<(Vec<String>, std::path::PathBuf)> = if include_path.is_file() {
        if name.is_empty() {
            return Err(syn::Error::new(
                input_span,
                format!("Resource name for file '{file}' is empty; set a file name with `alias`."),
            ));
        }
        vec![(name, include_path)]
    } else if include_path.is_dir() {
        let files = list_files_recursive(&include_path).map_err(|err| {
            syn::Error::new(
                input_span,
                format!(
                    "Failed to read directory '{}'.\n{err}",
                    include_path.display()
                ),
            )
        })?;
        files
            .into_iter()
            .filter_map(|absolute_path| {
                let relative_path = normalize_dir_separators(absolute_path.strip_prefix(&include_path)
                    .expect("list_files_recursive only returns files below include_path"));
                let relative_path = relative_path.to_string_lossy();
                // Like rcc, skip hidden files and directories.
                if is_hidden(&relative_path) {
                    return None;
                }
                let mut resource_path = name.clone();
                resource_path.extend(clean_path(&relative_path).into_iter().map(String::from));
                Some((resource_path, absolute_path))
            })
            .collect()
    } else {
        return Err(syn::Error::new(
            input_span,
            format!("Path '{}' does not exist.", include_path.display()),
        ));
    };
    let mut output = proc_macro2::TokenStream::new();
    for (resource_path, absolute_path) in files {
        let raw_data = std::fs::read(&absolute_path).map_err(|err| {
            syn::Error::new(
                input_span,
                format!(
                    "Failed to read file '{}'.\nError: {err}",
                    absolute_path.display()
                ),
            )
        })?;
        let folder_chain: Vec<&str> = prefix.iter().chain(&resource_path).map(String::as_str).collect();
        let file = build_qt_resource(&raw_data, &folder_chain);
        // The resource path can differ from the on-disk path (alias, stripped
        // `../`), so track the file by its absolute path.
        let tracked_path = absolute_path.to_string_lossy().into_owned();
        output.extend(quote! {
            // tell the compiler that a rebuild is required when #file changes.
            // include_bytes! is a build-in macro that has this side effect.
            let _ = include_bytes!(#tracked_path);
            qtbridge::qresource::register_bytes(&[
                #(#file),*
            ]);
        });
    }
    Ok(output)
}

/// Return path using '/' as directory separator
fn normalize_dir_separators(input: &Path) -> PathBuf {
    let str = input
        .as_os_str()
        .to_string_lossy()
        .to_string();
    // \u{5c} used for backslash character to avoid problems with gerrit.
    str.replace('\u{5c}', "/")
        .into()
}

fn list_files_recursive(root: &Path) -> std::io::Result<Vec<PathBuf>> {
    let mut files = Vec::new();

    for entry in std::fs::read_dir(root)? {
        let path = entry?.path();

        if path.is_dir() {
            files.extend(list_files_recursive(&path)?);
        } else if path.is_file() {
            files.push(path);
        }
    }

    Ok(files)
}

fn build_qt_resource(raw_data: &[u8], folder_chain: &[&str]) -> Vec<u8> {
    let overall_flags: usize = 0;
    let mut data = Vec::<u8>::new();
    let mut names_offsets = Vec::<usize>::new();

    let qt_hash = |key: &str| -> u32 {
        let mut h: u32 = 0;
        for unit in key.encode_utf16() {
            h = (h << 4).wrapping_add(unit as u32);
            h ^= (h & 0xf0000000) >> 23;
        }
        h & 0x0fffffff
    };

    let write_u32_be = |data: &mut Vec<u8>, start: usize, value: u32| {
        data[start..start + 4].copy_from_slice(&value.to_be_bytes());
    };

    let append_u64_be = |data: &mut Vec<u8>, value: u64| {
        data.extend_from_slice(&value.to_be_bytes());
    };

    let append_u32_be = |data: &mut Vec<u8>, value: u32| {
        data.extend_from_slice(&value.to_be_bytes());
    };

    let append_u16_be = |data: &mut Vec<u8>, value: u16| {
        data.extend_from_slice(&value.to_be_bytes());
    };

    let append_utf16_be = |data: &mut Vec<u8>, s: &str| {
        for unit in s.encode_utf16() {
            data.extend_from_slice(&unit.to_be_bytes());
        }
    };

    let append_folder_entry = |data: &mut Vec<u8>,
                               name_offset: u32,
                               flags: u16,
                               children_size: u32,
                               children_offset: u32,
                               date_modified: u64| {
        append_u32_be(data, name_offset);
        append_u16_be(data, flags);
        append_u32_be(data, children_size);
        append_u32_be(data, children_offset);
        append_u64_be(data, date_modified);
    };

    let append_file_entry = |data: &mut Vec<u8>,
                             name_offset: u32,
                             flags: u16,
                             territory: u16,
                             language: u16,
                             data_offset: u32,
                             date_modified: u64| {
        append_u32_be(data, name_offset);
        append_u16_be(data, flags);
        append_u16_be(data, territory);
        append_u16_be(data, language);
        append_u32_be(data, data_offset);
        append_u64_be(data, date_modified);
    };

    // see qtbase/src/tools/rcc
    // RCCResourceLibrary::output
    data.extend_from_slice(b"qres");
    append_u32_be(&mut data, 3); // version
    data.extend(std::iter::repeat_n(0, 16)); // reserve space

    // see qtbase/src/tools/rcc
    // RCCFileInfo::writeDataBlobs
    let data_offset = data.len();
    append_u32_be(&mut data, raw_data.len() as u32);
    data.extend_from_slice(raw_data);

    // see qtbase/src/tools/rcc
    // RCCResourceLibrary::writeDataNames
    let names_offset = data.len();
    for name in folder_chain {
        names_offsets.push(data.len() - names_offset);
        append_u16_be(&mut data, name.encode_utf16().count() as u16);
        append_u32_be(&mut data, qt_hash(name));
        append_utf16_be(&mut data, name);
    }

    // see qtbase/src/tools/rcc
    // RCCResourceLibrary::writeDataStructure
    let tree_offset = data.len();
    // root
    append_folder_entry(&mut data, 0, 2, 1, 1, 0);
    // folders
    for (i, n_off) in (2..).zip(names_offsets[..names_offsets.len().saturating_sub(1)].iter()) {
        append_folder_entry(&mut data, *n_off as u32, 2, 1, i, 0);
    }

    append_file_entry(&mut data, *names_offsets.last().unwrap() as u32, 0, 0, 1, 0, 0);

    // see qtbase/src/tools/rcc
    // RCCResourceLibrary::writeInitializer
    write_u32_be(&mut data, 8, tree_offset as u32);
    write_u32_be(&mut data, 12, data_offset as u32);
    write_u32_be(&mut data, 16, names_offset as u32);
    write_u32_be(&mut data, 20, overall_flags as u32);

    data
}

#[cfg(test)]
mod tests {
    use super::*;

    fn name(file: &str, alias: Option<&str>) -> String {
        resource_name(file, alias).join("/")
    }

    fn parse(input: &str) -> syn::Result<Input> {
        syn::parse_str(input)
    }

    fn input(file: &str, prefix: Option<&str>, alias: Option<&str>) -> Input {
        Input { file: file.into(), prefix: prefix.map(Into::into), alias: alias.map(Into::into) }
    }

    #[test]
    fn parses_named_arguments_in_any_order() {
        assert_eq!(parse(r#""a.qml""#).unwrap(), input("a.qml", None, None));
        assert_eq!(parse(r#""a.qml", prefix = "p""#).unwrap(), input("a.qml", Some("p"), None));
        assert_eq!(parse(r#""a.qml", alias = "b.qml", prefix = "p""#).unwrap(), input("a.qml", Some("p"), Some("b.qml")));
        assert_eq!(parse(r#""a.qml", prefix = "p", alias = "b.qml","#).unwrap(), input("a.qml", Some("p"), Some("b.qml")));
        assert_eq!(parse(r#""a.qml","#).unwrap(), input("a.qml", None, None));
    }

    #[test]
    fn rejects_other_arguments() {
        let error = |text: &str| parse(text).unwrap_err().to_string();
        assert!(error(r#""a.qml", "p""#).contains("prefix = "));
        assert!(error(r#""a.qml", name = "x""#).contains("unknown argument `name`"));
        assert!(error(r#""a.qml", alias = "x", alias = "y""#).contains("duplicate `alias`"));
        assert!(parse(r#""a.qml", alias"#).is_err());
        assert!(parse(r#""a.qml",,"#).is_err());
        assert!(parse("PATH").is_err());
    }

    #[test]
    fn name_is_path_as_written() {
        assert_eq!(name("example.txt", None), "example.txt");
        assert_eq!(name("text/example.txt", None), "text/example.txt");
        assert_eq!(name("./text//example.txt", None), "text/example.txt");
        assert_eq!(name("text\\example.txt", None), "text/example.txt");
    }

    #[test]
    fn name_strips_leading_parent_dirs_like_rcc() {
        assert_eq!(name("../qmldir", None), "qmldir");
        assert_eq!(name("../../qml/Main.qml", None), "qml/Main.qml");
        assert_eq!(name("a/../../b", None), "b");
        assert_eq!(name("qml/../qmldir", None), "qmldir");
    }

    #[test]
    fn hidden_files_and_dirs_are_detected() {
        assert!(is_hidden(".DS_Store"));
        assert!(is_hidden("sub/.hidden"));
        assert!(is_hidden(".git/config"));
        assert!(!is_hidden("sub/example.txt"));
        assert!(!is_hidden("./example.txt"));
        assert!(!is_hidden("file.with.dots"));
    }

    #[test]
    fn alias_replaces_name() {
        assert_eq!(name("../qml/Controls", Some("Controls")), "Controls");
        assert_eq!(name("ui/Theme.qml", Some("qml/Theme.qml")), "qml/Theme.qml");
        assert_eq!(name("dir", Some(".")), "");
    }

    #[test]
    fn prefix_is_cleaned() {
        assert_eq!(prefix_segments("/qt/qml/").unwrap(), ["qt", "qml"]);
        assert_eq!(prefix_segments("qt/./qml/a/..").unwrap(), ["qt", "qml"]);
        assert!(prefix_segments("").unwrap().is_empty());
        assert!(prefix_segments("../qt").is_err());
    }
}
