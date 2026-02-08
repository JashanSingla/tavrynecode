fn pack_deflate_level() -> u8 {
    if std::env::var("PROFILE").as_deref() == Ok("release") {
        10
    } else {
        1
    }
}

fn pack_languages() {
    let manifest = std::path::PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap());
    let out = std::path::PathBuf::from(std::env::var("OUT_DIR").unwrap());
    let level = pack_deflate_level();
    for lang in ["fr", "ms", "vi", "zh"] {
        let src = manifest.join("i18n").join(format!("{lang}.tsv"));
        println!("cargo:rerun-if-changed={}", src.display());
        let text = std::fs::read(&src).unwrap_or_default();
        let packed = miniz_oxide::deflate::compress_to_vec(&text, level);
        std::fs::write(out.join(format!("{lang}.tsv.z")), packed).expect("write language pack");
    }
}

fn pack_material_icons() {
    let manifest = std::path::PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap());
    let out = std::path::PathBuf::from(std::env::var("OUT_DIR").unwrap());
    let level = pack_deflate_level();
    let mat_dir = manifest.join("assets").join("material-icons");
    let json_path = mat_dir.join("material-icons.json");
    let icons_dir = mat_dir.join("icons");
    println!("cargo:rerun-if-changed={}", json_path.display());
    println!("cargo:rerun-if-changed={}", icons_dir.display());

    let json_raw =
        std::fs::read(&json_path).expect("read assets/material-icons/material-icons.json");
    let json_packed = miniz_oxide::deflate::compress_to_vec(&json_raw, level);
    std::fs::write(out.join("material-icons.json.z"), json_packed)
        .expect("write material-icons.json.z");

    let mut svgs: Vec<(String, Vec<u8>)> = std::fs::read_dir(&icons_dir)
        .expect("read assets/material-icons/icons")
        .flatten()
        .filter_map(|e| {
            let p = e.path();
            if p.extension().is_some_and(|x| x.eq_ignore_ascii_case("svg")) {
                let name = p.file_name()?.to_string_lossy().into_owned();
                let bytes = std::fs::read(&p).ok()?;
                Some((name, bytes))
            } else {
                None
            }
        })
        .collect();
    svgs.sort_by(|a, b| a.0.cmp(&b.0));

    const CHUNK_SIZE: usize = 32;
    let mut chunks_meta: Vec<(u32, u32, u32)> = Vec::new();
    let mut entries_meta: Vec<(String, u16, u32, u32)> = Vec::with_capacity(svgs.len());
    let mut payload: Vec<u8> = Vec::new();

    for (chunk_idx, group) in svgs.chunks(CHUNK_SIZE).enumerate() {
        let mut raw_chunk = Vec::new();
        for (name, bytes) in group {
            let off = raw_chunk.len() as u32;
            let len = bytes.len() as u32;
            raw_chunk.extend_from_slice(bytes);
            entries_meta.push((name.clone(), chunk_idx as u16, off, len));
        }
        let compressed = miniz_oxide::deflate::compress_to_vec(&raw_chunk, level);
        let data_offset = payload.len() as u32;
        let comp_len = compressed.len() as u32;
        let raw_len = raw_chunk.len() as u32;
        payload.extend_from_slice(&compressed);
        chunks_meta.push((data_offset, comp_len, raw_len));
    }

    let mut pack =
        Vec::with_capacity(64 + chunks_meta.len() * 12 + entries_meta.len() * 32 + payload.len());
    pack.extend_from_slice(&(chunks_meta.len() as u32).to_le_bytes());
    for (off, comp, raw) in &chunks_meta {
        pack.extend_from_slice(&off.to_le_bytes());
        pack.extend_from_slice(&comp.to_le_bytes());
        pack.extend_from_slice(&raw.to_le_bytes());
    }
    pack.extend_from_slice(&(entries_meta.len() as u32).to_le_bytes());
    for (name, cidx, off, len) in &entries_meta {
        let nb = name.as_bytes();
        pack.extend_from_slice(&(nb.len() as u16).to_le_bytes());
        pack.extend_from_slice(nb);
        pack.extend_from_slice(&cidx.to_le_bytes());
        pack.extend_from_slice(&off.to_le_bytes());
        pack.extend_from_slice(&len.to_le_bytes());
    }
    pack.extend_from_slice(&payload);
    std::fs::write(out.join("material-icons.pack"), pack).expect("write material-icons.pack");
}

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=assets/icon.ico");
    println!("cargo:rerun-if-env-changed=TAVRYNECODE_BUILD");

    let build = match std::env::var("TAVRYNECODE_BUILD") {
        Ok(b) if valid_tag(&b) => b,
        Ok(b) if !b.is_empty() => {
            panic!("TAVRYNECODE_BUILD must look like v0.0.1-pre.1 or v0.1.0, got {b:?}")
        }
        _ => default_version_tag(),
    };
    println!("cargo:rustc-env=TAVRYNECODE_BUILD={build}");
    compile_zig_accel();
    release_builds(&build);
    pack_languages();
    pack_material_icons();

    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    let out = std::path::PathBuf::from(std::env::var("OUT_DIR").unwrap());
    let manifest = std::path::PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap());
    std::fs::copy(manifest.join("assets/icon.ico"), out.join("tavrynecode.ico")).expect("copy icon");

    let (v0, v1, v2, v3) = win_version(&build);
    let rc = format!(
        r#"1 ICON "tavrynecode.ico"
1 VERSIONINFO
FILEVERSION {v0},{v1},{v2},{v3}
PRODUCTVERSION {v0},{v1},{v2},{v3}
BEGIN
  BLOCK "StringFileInfo"
  BEGIN
    BLOCK "040904B0"
    BEGIN
      VALUE "CompanyName", "Jashan Singla"
      VALUE "FileDescription", "Tavryne Code"
      VALUE "ProductName", "Tavryne Code"
      VALUE "FileVersion", "{build}"
      VALUE "ProductVersion", "{build}"
      VALUE "OriginalFilename", "TavryneCode.exe"
      VALUE "LegalCopyright", "Copyright (C) 2026 Jashan Singla and contributors. GPL-3.0-or-later"
    END
  END
  BLOCK "VarFileInfo"
  BEGIN
    VALUE "Translation", 0x409, 1200
  END
END
"#
    );
    let rc_path = out.join("tavrynecode.rc");
    std::fs::write(&rc_path, rc).expect("write rc");
    embed_resource::compile(&rc_path, embed_resource::NONE)
        .manifest_optional()
        .expect("embed resources");
}

fn zig_target(rust_target: &str) -> Option<&'static str> {
    Some(match rust_target {
        "x86_64-pc-windows-gnu" => "x86_64-windows-gnu",
        "x86_64-pc-windows-msvc" => "x86_64-windows-msvc",
        "aarch64-pc-windows-msvc" => "aarch64-windows-msvc",
        "x86_64-unknown-linux-gnu" => "x86_64-linux-gnu",
        "aarch64-unknown-linux-gnu" => "aarch64-linux-gnu",
        "x86_64-apple-darwin" => "x86_64-macos",
        "aarch64-apple-darwin" => "aarch64-macos",
        _ => return None,
    })
}

fn find_zig() -> Option<std::path::PathBuf> {
    if let Some(p) = std::env::var_os("ZIG").filter(|v| !v.is_empty()) {
        return Some(std::path::PathBuf::from(p));
    }
    if std::process::Command::new("zig")
        .arg("version")
        .output()
        .is_ok_and(|o| o.status.success())
    {
        return Some(std::path::PathBuf::from("zig"));
    }
    #[cfg(windows)]
    if let Some(local) = std::env::var_os("LOCALAPPDATA") {
        let winget_zig = std::path::PathBuf::from(local).join("Microsoft/WinGet/Links/zig.exe");
        if winget_zig.is_file() {
            return Some(winget_zig);
        }
    }
    None
}

fn compile_zig_accel() {
    println!("cargo::rustc-check-cfg=cfg(flux_zig)");
    println!("cargo:rerun-if-changed=zig/src/flux_accel.zig");
    println!("cargo:rerun-if-env-changed=TAVRYNECODE_NO_ZIG");
    println!("cargo:rerun-if-env-changed=ZIG");

    if std::env::var("TAVRYNECODE_NO_ZIG").as_deref() == Ok("1") {
        return;
    }
    let Some(zig) = find_zig() else { return };
    let rust_target = std::env::var("TARGET").unwrap_or_default();
    let Some(ztarget) = zig_target(&rust_target) else {
        return;
    };

    let manifest = std::path::PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap());
    let src = manifest.join("zig/src/flux_accel.zig");
    if !src.is_file() {
        return;
    }
    let out = std::path::PathBuf::from(std::env::var("OUT_DIR").unwrap());
    let lib_name = if rust_target.contains("windows-msvc") {
        "flux_accel.lib"
    } else {
        "libflux_accel.a"
    };
    let out_lib = out.join(lib_name);

    let run = |opt_args: &[&str]| -> bool {
        let mut cmd = std::process::Command::new(&zig);
        cmd.current_dir(&out)
            .arg("build-lib")
            .arg(&src)
            .arg("-static")
            .args(opt_args)
            .args(["-fsingle-threaded", "-fno-stack-check", "-target", ztarget])
            .arg(format!("-femit-bin={}", out_lib.display()));
        if !rust_target.contains("windows") {
            cmd.arg("-fPIC");
        }
        cmd.output().is_ok_and(|o| o.status.success()) && out_lib.is_file()
    };

    if run(&["-O", "fast"]) || run(&["-OReleaseFast"]) {
        println!("cargo:rustc-link-search=native={}", out.display());
        println!("cargo:rustc-link-lib=static=flux_accel");
        println!("cargo:rustc-cfg=flux_zig");
    }
}

fn release_builds(this_build: &str) {
    use std::collections::HashMap;
    println!("cargo:rerun-if-changed=changelog.flux");
    let manifest = std::path::PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap());
    let out = std::path::PathBuf::from(std::env::var("OUT_DIR").unwrap());
    let git = |args: &[&str]| -> Option<String> {
        let o = std::process::Command::new("git")
            .args(args)
            .current_dir(&manifest)
            .output()
            .ok()?;
        o.status
            .success()
            .then(|| String::from_utf8_lossy(&o.stdout).into_owned())
    };

    let mut tag_targets: Vec<(String, String)> = git(&[
        "for-each-ref",
        "--format=%(refname:short)%09%(*objectname)%09%(objectname)",
        "refs/tags",
    ])
    .unwrap_or_default()
    .lines()
    .filter_map(|l| {
        let mut parts = l.split('\t');
        let tag = parts.next()?.trim();
        if !is_any_release_tag(tag) {
            return None;
        }
        let deref = parts.next().unwrap_or("").trim();
        let obj = parts.next().unwrap_or("").trim();
        let sha = if deref.is_empty() { obj } else { deref };
        (!tag.is_empty() && !sha.is_empty()).then(|| (tag.to_string(), sha.to_string()))
    })
    .collect();
    tag_targets.sort_by(|a, b| compare_release_tags(&a.0, &b.0));

    let mut earliest_tag: HashMap<String, String> = HashMap::new();
    let mut first_commit: HashMap<String, String> = HashMap::new();
    if !tag_targets.is_empty() {
        let mut parents_map: HashMap<String, Vec<String>> = HashMap::new();
        for line in git(&["rev-list", "--parents", "--all"])
            .unwrap_or_default()
            .lines()
        {
            let mut it = line.split_whitespace();
            if let Some(sha) = it.next() {
                parents_map.insert(sha.to_string(), it.map(str::to_string).collect());
            }
        }
        // Propagate release tags in ascending order so first write per ancestor is earliest tag.
        let mut stack: Vec<String> = Vec::new();
        for (tag, target) in tag_targets {
            stack.push(target);
            while let Some(cur) = stack.pop() {
                if earliest_tag.contains_key(&cur) {
                    continue;
                }
                if let Some(ps) = parents_map.get(&cur) {
                    for p in ps {
                        if !earliest_tag.contains_key(p) {
                            stack.push(p.clone());
                        }
                    }
                }
                earliest_tag.insert(cur, tag.clone());
            }
        }

        let mut cur_commit = String::new();
        for line in git(&[
            "log",
            "--reverse",
            "--format=COMMIT:%H",
            "-p",
            "-U0",
            "--",
            "changelog.flux",
        ])
        .unwrap_or_default()
        .lines()
        {
            if let Some(h) = line.strip_prefix("COMMIT:") {
                cur_commit = h.trim().to_string();
            } else if !cur_commit.is_empty() && line.starts_with('+') && !line.starts_with("+++") {
                if let Some(t) = line[1..]
                    .trim_end()
                    .strip_prefix("@title en:")
                    .map(str::trim)
                {
                    if !t.is_empty() {
                        first_commit
                            .entry(t.to_string())
                            .or_insert_with(|| cur_commit.clone());
                    }
                }
            }
        }
    }

    let mut rows = String::new();
    let tagged = !earliest_tag.is_empty();
    let text = std::fs::read_to_string(manifest.join("changelog.flux")).unwrap_or_default();
    for line in text.lines() {
        let Some(title) = line.trim_end().strip_prefix("@title en:").map(str::trim) else {
            continue;
        };
        if title.is_empty() || title == "..." || !tagged {
            continue;
        }
        let build = first_commit
            .get(title)
            .and_then(|sha| earliest_tag.get(sha))
            .map(String::as_str)
            .unwrap_or(this_build);
        rows.push_str(&format!("    ({title:?}, {build:?}),\n"));
    }

    // Group recent non-merge commits by release tag so What's New always has real entries even when
    // a hotfix ships without a manual prose section in changelog.flux.
    let mut commit_groups: Vec<(String, String, Vec<String>)> = Vec::new();
    let mut group_idx: HashMap<String, usize> = HashMap::new();
    for line in git(&["log", "--no-merges", "-n", "80", "--format=%H\t%cs\t%s"])
        .unwrap_or_default()
        .lines()
    {
        let mut parts = line.splitn(3, '\t');
        let Some(sha) = parts.next().map(str::trim).filter(|s| !s.is_empty()) else {
            continue;
        };
        let Some(date) = parts.next().map(str::trim).filter(|s| s.len() == 10) else {
            continue;
        };
        let Some(subject) = parts.next().map(str::trim).filter(|s| !s.is_empty()) else {
            continue;
        };
        let tag = earliest_tag
            .get(sha)
            .map(String::as_str)
            .unwrap_or(this_build)
            .to_string();
        if let Some(&idx) = group_idx.get(&tag) {
            if commit_groups[idx].2.len() < 25 {
                commit_groups[idx].2.push(subject.to_string());
            }
        } else if commit_groups.len() < 15 {
            group_idx.insert(tag.clone(), commit_groups.len());
            commit_groups.push((tag, date.to_string(), vec![subject.to_string()]));
        }
    }
    let mut commit_rows = String::new();
    for (tag, date, subjects) in commit_groups {
        let items: String = subjects.iter().map(|s| format!("{s:?}, ")).collect();
        commit_rows.push_str(&format!("    ({tag:?}, {date:?}, &[{items}]),\n"));
    }

    let src = format!(
        "/// (release title, the build it came in), from git; see build.rs.\n\
         pub const RELEASE_BUILDS: &[(&str, &str)] = &[\n{rows}];\n\
         /// (release tag, date, commit subjects), from git; fallback when changelog.flux has no newer entry.\n\
         pub const RELEASE_COMMITS: &[(&str, &str, &[&str])] = &[\n{commit_rows}];\n"
    );
    std::fs::write(out.join("release_builds.rs"), src).expect("write release_builds.rs");
}

fn default_version_tag() -> String {
    let ver = std::env::var("CARGO_PKG_VERSION").unwrap_or_else(|_| "0.0.1-pre.1".to_string());
    if ver.starts_with('v') {
        ver
    } else {
        format!("v{ver}")
    }
}

fn parse_semver_tag(b: &str) -> Option<(u16, u16, u16, bool, String, u16)> {
    let rest = b.strip_prefix('v')?;
    let (core, pre) = match rest.split_once('-') {
        Some((c, p)) => (c, Some(p)),
        None => (rest, None),
    };
    let mut nums = core.split('.');
    let major: u16 = nums.next()?.parse().ok()?;
    let minor: u16 = nums.next()?.parse().ok()?;
    let patch: u16 = nums.next()?.parse().ok()?;
    if nums.next().is_some() {
        return None;
    }
    match pre {
        None => Some((major, minor, patch, true, String::new(), 0)),
        Some(p) => {
            if p.is_empty()
                || !p
                    .bytes()
                    .all(|c| c.is_ascii_alphanumeric() || c == b'.' || c == b'-')
            {
                return None;
            }
            let (kind, num) = match p.rsplit_once('.') {
                Some((k, n)) if !k.is_empty() => match n.parse::<u16>() {
                    Ok(v) => (k.to_string(), v),
                    Err(_) => (p.to_string(), 0),
                },
                _ => (p.to_string(), 0),
            };
            Some((major, minor, patch, false, kind, num))
        }
    }
}

fn valid_tag(b: &str) -> bool {
    parse_semver_tag(b).is_some()
}

fn valid_legacy_build_dev(b: &str) -> bool {
    let Some(rest) = b.strip_prefix("BuildDev-") else {
        return false;
    };
    let parts: Vec<&str> = rest.split('-').collect();
    let widths = [4, 2, 2, 2, 2, 2];
    parts.len() == 6
        && parts
            .iter()
            .zip(widths)
            .all(|(p, w)| p.len() == w && p.bytes().all(|c| c.is_ascii_digit()))
}

const LEGACY_BRIDGE_TAG: &str = "BuildDev-2026-12-31-23-59-59";

fn is_any_release_tag(b: &str) -> bool {
    b != LEGACY_BRIDGE_TAG && (valid_tag(b) || valid_legacy_build_dev(b))
}

fn compare_release_tags(a: &str, b: &str) -> std::cmp::Ordering {
    match (parse_semver_tag(a), parse_semver_tag(b)) {
        (Some(sa), Some(sb)) => sa.cmp(&sb),
        (Some(_), None) => std::cmp::Ordering::Greater,
        (None, Some(_)) => std::cmp::Ordering::Less,
        (None, None) => a.cmp(b),
    }
}

fn win_version(build: &str) -> (u16, u16, u16, u16) {
    if let Some((maj, min, pat, _, _, pre_num)) = parse_semver_tag(build) {
        return (maj, min, pat, pre_num);
    }
    (0, 0, 1, 0)
}
