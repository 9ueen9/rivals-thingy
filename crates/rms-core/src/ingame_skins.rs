//! The skin list the F8 menu shows. Which skins exist comes from the game's own skin table, read with rivals-cli while the mod is built; their names come from
//! the hero / skin ID list the Skin Swap page uses. The result is written into the mod as one Blueprint function, `RmsHeroSkins(HeroID) -> List`.
use crate::json::V;
use std::collections::{BTreeMap, BTreeSet, HashMap};

/// the game's table of skins
pub const TABLE: &str = "/Game/Marvel/Data/DataTable/HeroGallery/UISkinTable";
/// fewer ids than this and the table was not read the way expected: the name list is used instead
pub const TABLE_MIN: usize = 100;

/// `1054001`: four digits of hero, three of skin
fn is_skin_id(s: &str) -> bool { s.len() == 7 && s.bytes().all(|c| c.is_ascii_digit()) && !s.ends_with("000") && ("1011"..="1099").contains(&&s[..4]) }
fn ids_in_text(t: &str, out: &mut BTreeSet<String>) { for run in t.split(|c: char| !c.is_ascii_digit()) { if is_skin_id(run) { out.insert(run.to_string()); } } }

/// every skin id a JSON answer mentions: row names, numbers and asset paths alike (the table's column names are not known to the app, so all of them are read)
pub fn skin_ids_in(doc: &V, out: &mut BTreeSet<String>) {
    match doc {
        V::Int(i) => ids_in_text(&i.to_string(), out),
        V::Num(f) if f.fract() == 0.0 => ids_in_text(&(*f as i64).to_string(), out),
        V::Str(s) => ids_in_text(s, out),
        V::Arr(a) => a.iter().for_each(|v| skin_ids_in(v, out)),
        V::Obj(o) => o.iter().for_each(|(k, v)| { ids_in_text(k, out); skin_ids_in(v, out); }),
        _ => {}
    }
}

/// the skins the game has a file of their own for: `.../Characters/<hero>/<skin>/<skin>_ChildBP.uasset` (a hero with forms also has `<skin>_10251_ChildBP`).
/// The menu puts a skin on by handing the character that file, so only these can be chosen.
pub fn body_ids<'a>(paths: impl Iterator<Item = &'a str>, out: &mut BTreeSet<String>) {
    for p in paths {
        let p = p.replace('\\', "/"); let parts: Vec<&str> = p.split('/').collect();
        let [.., top, hero, skin, file] = parts.as_slice() else { continue };
        if !top.eq_ignore_ascii_case("Characters") || !is_skin_id(skin) || !skin.starts_with(*hero) { continue; }
        let Some(mid) = file.to_ascii_lowercase().strip_prefix(*skin).and_then(|r| r.strip_suffix("_childbp.uasset").map(String::from)) else { continue };
        if mid.is_empty() || (mid.len() == 6 && mid.starts_with('_') && mid[1..].bytes().all(|c| c.is_ascii_digit())) { out.insert(skin.to_string()); }
    }
}

/// a name as the menu can take it: plain ASCII without the characters the list and the script text are split by
fn clean(t: &str) -> String {
    let s: String = t.chars().filter_map(|c| match c {
        '\u{2018}' | '\u{2019}' | '\u{201C}' | '\u{201D}' | '"' => Some('\''),
        '|' | ';' | '\\' => Some(' '),
        c if c.is_ascii() && !c.is_ascii_control() => Some(c),
        _ => None,
    }).collect();
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}
/// `GODDESS OF THUNDER` -> `Goddess Of Thunder`; a name that already mixes cases is left alone
fn calm(t: &str) -> String {
    if t.chars().any(|c| c.is_ascii_lowercase()) { return t.to_string(); }
    let mut up = true;
    t.chars().map(|c| { let o = if up { c.to_ascii_uppercase() } else { c.to_ascii_lowercase() }; up = c == ' ' || c == '-' || c == '(' || c == ':'; o }).collect()
}

/// (hero id, `Hero name;skin id|label;skin id|label...`) for every hero `ids` has a skin of. Every hero also gets its default skin (…001).
pub fn lists(ids: &BTreeSet<String>, heroes: &HashMap<String, String>, skins: &HashMap<String, String>) -> Vec<(String, String)> {
    let mut by: BTreeMap<&str, BTreeSet<String>> = BTreeMap::new();
    for id in ids.iter().filter(|i| is_skin_id(i)) { by.entry(&id[..4]).or_default().insert(id.clone()); }
    by.into_iter().map(|(hero, mut set)| {
        set.insert(format!("{hero}001"));
        let name = heroes.get(hero).map(|n| clean(n)).filter(|n| !n.is_empty()).unwrap_or_else(|| format!("Hero {hero}"));
        let mut text = name;
        for id in set {
            let label = skins.get(&id).map(|n| calm(&clean(n))).filter(|n| !n.is_empty()).unwrap_or_else(|| if id.ends_with("001") { "Default".to_string() } else { format!("Skin {}", &id[4..]) });
            text.push_str(&format!(";{id}|{label}"));
        }
        (hero.to_string(), text)
    }).collect()
}

/// the assembler text of `RmsHeroSkins(HeroID: Int) -> List: Str` for those lists
pub fn script(lists: &[(String, String)]) -> String {
    let mut o = vec!["local IsH: Bool".to_string(), "Let LocalOutVariable(List) = \"\"".to_string()];
    for (hero, text) in lists {
        o.push(format!("LetBool LocalVariable(IsH) = CallMath /Script/Engine.KismetMathLibrary:EqualEqual_IntInt(LocalVariable(HeroID), {hero})"));
        o.push(format!("Jump @h{hero} unless LocalVariable(IsH)"));
        o.push(format!("Let LocalOutVariable(List) = \"{text}\""));
        o.push("Jump @done".to_string());
        o.push(format!("@h{hero}:"));
    }
    o.extend(["@done:", "Return Nothing", "EndOfScript", ""].map(String::from));
    o.join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::json;
    #[test] fn reads_ids_out_of_whatever_the_table_holds() {
        let doc = json::parse(r#"{"row_struct":"S","rows":[{"__row":"1054001","Icon":"/Game/Marvel/Characters/1016/1016502/x_1016502"},{"__row":"r2","SkinID":1015100,"Price":1000000,"Code":"10151000 2011001"}]}"#).unwrap();
        let mut ids = BTreeSet::new(); skin_ids_in(&doc, &mut ids);
        assert_eq!(ids.into_iter().collect::<Vec<_>>(), ["1015100", "1016502", "1054001"]);
    }
    #[test] fn only_a_skins_own_body_file_counts() {
        let files = ["Marvel/Content/Marvel/Characters/1014/1014504/1014504_ChildBP.uasset", "Marvel\\Content\\Marvel\\Characters\\1025\\1025001\\1025001_10251_ChildBP.uasset",
            "Marvel/Content/Marvel/Characters/1014/1014504/1014504_ChildBP.uexp", "Marvel/Content/Marvel/Characters/1014/1014505/1014505_ShowBP.uasset", "Marvel/Content/Marvel/Characters/1016/1016001/1016001_PhantomSummoned_ChildBP.uasset",
            "Marvel/Content/Marvel/Characters/1014/1014800/Weapons/1014800_ChildBP.uasset", "Marvel/Content/Marvel/Characters/Common/x/1014100_ChildBP.uasset"];
        let mut ids = BTreeSet::new(); body_ids(files.into_iter(), &mut ids);
        assert_eq!(ids.into_iter().collect::<Vec<_>>(), ["1014504", "1025001"]);
    }
    #[test] fn one_list_per_hero_with_the_default_first_and_names_that_cannot_break_the_script() {
        let ids: BTreeSet<String> = ["1016502", "1016100", "1054802"].iter().map(|s| s.to_string()).collect();
        let heroes = HashMap::from([("1016".to_string(), "Loki".to_string())]);
        let skins = HashMap::from([("1016502".to_string(), "LADY LOKI".to_string()), ("1016100".to_string(), "Frost \"Giant\"; |x\\".to_string())]);
        let l = lists(&ids, &heroes, &skins);
        assert_eq!(l, vec![("1016".to_string(), "Loki;1016001|Default;1016100|Frost 'Giant' x;1016502|Lady Loki".to_string()), ("1054".to_string(), "Hero 1054;1054001|Default;1054802|Skin 802".to_string())]);
        let s = script(&l); let lines: Vec<&str> = s.lines().collect();
        assert_eq!(lines[1], "Let LocalOutVariable(List) = \"\"", "an unknown hero gets an empty list");
        assert!(s.contains("EqualEqual_IntInt(LocalVariable(HeroID), 1016)") && s.contains("Jump @h1054 unless") && s.trim_end().ends_with("@done:\nReturn Nothing\nEndOfScript"), "{s}");
    }
}
