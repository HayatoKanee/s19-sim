//! Labels and optional display assets. No balance data is read from art packs.
use crate::{Error, Options};
use s19sim::{
    rules::RULES,
    season::{catalog::CARDS, items::ITEMS},
};
use serde_json::{json, Value};
use std::{
    collections::{BTreeMap, HashMap},
    fs,
    io::Read,
    path::Path,
};

type Label = [&'static str; 3]; // English, Chinese, basename of the supplied icon
type Images = BTreeMap<usize, String>;
const MAX_IMAGE: u64 = 512 * 1024;
macro_rules! pictures {
    ($($i:literal),*) => { &[$(include_bytes!(concat!("portraits/", stringify!($i), ".png"))),*] };
}
const ICONS: &[&[u8]] = pictures!(
    0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18, 19, 20, 21, 22, 23, 24, 25,
    26, 27, 28, 29, 30, 31, 32, 33, 34, 35, 36, 37, 38, 39, 40, 41, 42, 43, 44, 45, 46, 47, 48, 49,
    50, 51, 52, 53, 54, 55, 56, 57, 58, 59, 60, 61, 62, 63, 64, 65, 66, 67, 68, 69, 70, 71, 72, 73,
    74, 75, 76, 77, 78, 79, 80, 81, 82, 83, 84, 85, 86, 87, 88, 89, 90, 91, 92, 93
);

fn data_url(bytes: &[u8]) -> Result<String, Error> {
    let mime = if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        "png"
    } else if bytes.starts_with(b"\xff\xd8\xff") {
        "jpeg"
    } else if bytes.starts_with(b"RIFF") && bytes.get(8..12) == Some(b"WEBP") {
        "webp"
    } else {
        return Err("expected PNG, JPEG or WebP".into());
    };
    const B64: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut uri = format!("data:image/{mime};base64,");
    uri.reserve(bytes.len().div_ceil(3) * 4);
    for c in bytes.chunks(3) {
        let n = u32::from_be_bytes([0, c[0], *c.get(1).unwrap_or(&0), *c.get(2).unwrap_or(&0)]);
        for i in 0..4 {
            uri.push(if i > c.len() {
                '='
            } else {
                B64[((n >> (18 - 6 * i)) & 63) as usize] as char
            });
        }
    }
    Ok(uri)
}

fn read_image(path: &Path) -> Result<Option<String>, Error> {
    let meta = match fs::symlink_metadata(path) {
        Ok(m) => m,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e.into()),
    };
    if !meta.is_file() {
        return Ok(None);
    }
    let mut bytes = Vec::new();
    fs::File::open(path)?
        .take(MAX_IMAGE + 1)
        .read_to_end(&mut bytes)?;
    if bytes.len() as u64 > MAX_IMAGE {
        return Err(format!("image over 512 KiB: {}", path.display()).into());
    }
    Ok(Some(
        data_url(&bytes).map_err(|e| format!("{}: {e}", path.display()))?,
    ))
}

fn read_pack(
    dir: &Path,
    labels: &[Label],
    base: usize,
    wanted: impl Fn(usize) -> bool,
) -> Result<Images, Error> {
    let mut result = Images::new();
    for (i, label) in labels.iter().enumerate() {
        if label[2].is_empty() || !wanted(i) {
            continue;
        }
        if let Some(data) = read_image(&dir.join(label[2]))? {
            result.insert(i + base, data);
        }
    }
    Ok(result)
}
fn aliases(units: &[Label]) -> Vec<Vec<String>> {
    let mut result = Vec::new();
    for (i, [en, zh, icon]) in units.iter().enumerate() {
        let stem = icon.trim_end_matches(".png");
        let mut names = vec![i.to_string(), stem.to_lowercase(), stem.to_owned()];
        for name in [en, zh] {
            if !name.contains(" · ") {
                names.push(name.to_lowercase());
            }
        }
        result.push(names);
    }
    result
}

fn overrides(dir: &Path, names: &[Vec<String>], images: &mut Images) -> Result<(), Error> {
    let mut count = 0;
    for (i, keys) in names.iter().enumerate() {
        'unit: for key in keys {
            // Avoid path components from translated labels.
            if key.contains(['/', '\\', ':']) {
                continue;
            }
            for ext in ["png", "webp", "jpg", "jpeg"] {
                if let Some(uri) = read_image(&dir.join(format!("{key}.{ext}")))? {
                    images.insert(i, uri);
                    count += 1;
                    break 'unit;
                }
            }
        }
    }
    if count == 0 {
        return Err("no matching portraits in --portraits directory".into());
    }
    Ok(())
}

pub fn populate(data: &mut Value, options: &Options) -> Result<(), Error> {
    let units: Vec<Label> = serde_json::from_str(include_str!("units.data"))?;
    let traits: Vec<Label> = serde_json::from_str(include_str!("traits.data"))?;
    let items: Vec<Label> = serde_json::from_str(include_str!("items.data"))?;
    let augments: Vec<Label> = serde_json::from_str(include_str!("augments.data"))?;
    if units.len() != RULES.units.len()
        || units.len() != ICONS.len()
        || traits.len() != 27
        || items.len() != ITEMS.len()
        || augments.len() != CARDS.len()
    {
        return Err("viewer catalog size mismatch".into());
    }
    let names = aliases(&units);
    data["portraitNames"] = json!({"icon":names});
    for (col, locale) in ["en", "zh"].into_iter().enumerate() {
        let labels = |list: &[Label]| list.iter().map(|a| a[col]).collect::<Vec<_>>();
        let mut item_names = vec![""];
        item_names.extend(labels(&items));
        let perks = CARDS
            .iter()
            .map(|c| (&c.key, augments[c.id as usize - 1][col]))
            .collect::<BTreeMap<_, _>>();
        data["languages"][locale] = json!({"units":labels(&units),"groups":labels(&traits),"items":item_names,"augments":perks});
    }
    if options.no_art {
        return Ok(());
    }
    let mut icons = Images::new();
    for (i, bytes) in ICONS.iter().enumerate() {
        icons.insert(i, data_url(bytes)?);
    }
    if let Some(dir) = &options.portraits {
        overrides(dir, &names, &mut icons)?;
    }
    data["portraits"] = json!({"icon":icons});
    if let Some(dir) = &options.ddragon {
        let root = dir.join("img");
        if !root.is_dir() {
            return Err("--ddragon should contain img/".into());
        }
        // Only the offered/owned cards are visible in this match. Avoid
        // embedding hundreds of unrelated images in each offline document.
        let used = data["rounds"]
            .as_array()
            .into_iter()
            .flatten()
            .flat_map(|round| round["steps"].as_array().into_iter().flatten())
            .flat_map(|seat| seat.as_array().into_iter().flatten())
            .flat_map(|obs| {
                ["perks", "upgrades"]
                    .into_iter()
                    .flat_map(move |kind| obs["phase"][kind].as_array().into_iter().flatten())
            })
            .filter_map(Value::as_str)
            .collect::<std::collections::BTreeSet<_>>();
        let gear = read_pack(&root.join("tft-item"), &items, 1, |_| true)?;
        let groups = read_pack(&root.join("tft-trait"), &traits, 0, |_| true)?;
        let cards = read_pack(&root.join("tft-augment"), &augments, 1, |i| {
            used.contains(CARDS[i].key.as_str())
        })?;
        let perks = cards
            .iter()
            .map(|(i, uri)| (&CARDS[*i - 1].key, uri))
            .collect::<BTreeMap<_, _>>();
        eprintln!(
            "Local icons: {} items, {} augments, {} traits",
            gear.len(),
            perks.len(),
            groups.len()
        );
        if gear.is_empty() && cards.is_empty() && groups.is_empty() {
            return Err("no 16.24.1 icons found".into());
        }
        data["art"] = json!({"items":gear,"augments":perks,"groups":groups});
    }
    Ok(())
}

/// Map the model's effective loadout back to one-based inventory IDs.
pub fn gear_index() -> HashMap<String, u16> {
    ITEMS
        .iter()
        .filter_map(|row| {
            let key = serde_json::to_value(row.gear?).ok()?;
            Some((key.as_str()?.to_owned(), row.id))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn all_portraits_and_labels_match() {
        let mut value = json!({});
        populate(&mut value, &Options::default()).unwrap();
        assert_eq!(value["portraits"]["icon"].as_object().unwrap().len(), 94);
        assert_eq!(value["languages"]["en"]["units"][43], "Malzahar");
        assert_eq!(value["languages"]["zh"]["units"][43], "玛尔扎哈");
        assert_ne!(
            value["languages"]["en"]["units"][71],
            value["languages"]["en"]["units"][72]
        );
        for i in 0..94 {
            assert!(value["portraits"]["icon"][i.to_string()]
                .as_str()
                .unwrap()
                .starts_with("data:image/png;base64,iVBOR"));
        }
        assert_eq!(gear_index()["bow"], 1);
        for (filename, keys) in [
            (
                include_str!("items.data"),
                ITEMS.iter().map(|x| &x.key).collect::<Vec<_>>(),
            ),
            (
                include_str!("augments.data"),
                CARDS.iter().map(|x| &x.key).collect::<Vec<_>>(),
            ),
        ] {
            let rows: Vec<Label> = serde_json::from_str(filename).unwrap();
            for (row, key) in rows.iter().zip(keys) {
                assert!(!row[0].is_empty() && !row[1].is_empty());
                if !row[2].is_empty() {
                    assert!(
                        row[2].trim_end_matches(".png").eq_ignore_ascii_case(key),
                        "{key} -> {}",
                        row[2]
                    )
                }
            }
        }
    }
    #[test]
    fn restrict_formats_and_pad_base64() {
        for (bytes, tail) in [
            (b"\xff\xd8\xff".as_slice(), "/9j/"),
            (b"\xff\xd8\xffa", "/9j/YQ=="),
            (b"\xff\xd8\xffab", "/9j/YWI="),
        ] {
            assert_eq!(
                data_url(bytes).unwrap(),
                format!("data:image/jpeg;base64,{tail}")
            )
        }
        assert!(data_url(b"<svg/>").is_err());
    }
}
