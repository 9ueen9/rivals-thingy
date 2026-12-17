//! What the Skin Swap build log leaves out: lines about other skins / other heroes (same rules as lib/buildlog.js).

/// engine note about another skin of the same hero ("     skin 003 LikeBP does not reference the default - not needed"): the line "re-pointed N Blueprint files of M other skins" says it
pub fn quiet_line(l: &str) -> bool { l.starts_with(char::is_whitespace) && l.trim_start().starts_with("skin ") && l.ends_with("BP does not reference the default - not needed") }

/// the hero a table line (MVP scene, Costumes background, voice, portrait) is about - the shared table mod holds every swapped hero - or None when the line is not about one
pub fn table_line_hero(l: &str) -> Option<String> {
    let four = |s: &str, extra: usize, then: Option<char>| -> Option<String> {
        let b = s.as_bytes(); if b.len() < 4 || !b[..4].iter().all(u8::is_ascii_digit) { return None; }
        if extra > 0 { if b.len() < 4 + extra || !b[4..4 + extra].iter().all(u8::is_ascii_digit) { return None; } if let Some(c) = then { if s[4 + extra..].chars().next() != Some(c) { return None; } } }
        Some(s[..4].to_string())
    };
    for p in ["MVP skin ", "BG skin ", "VOICE skin "] { if let Some(r) = l.strip_prefix(p) { return four(r, 3, Some(' ')); } }
    if let Some(r) = l.strip_prefix("VOICE state animations (walk, jump...) of skin ") { return four(r, 3, Some(':')); }
    for p in ["PORTRAIT skin ", "PORTRAIT hero "] { if let Some(r) = l.strip_prefix(p) { return four(r, 0, None); } }
    l.strip_prefix("PORTRAIT (names of img_skin_").and_then(|r| four(r, 0, None))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn build_log_is_about_the_skin_being_built() {
        for (l, h) in [("MVP skin 1036001 now plays the MVP scene of skin 1036002 (scene 1036002316, the shared MVP map)", Some("1036")), ("BG skin 1033001 now uses the Costumes-page background of skin 003 (skin_1033003, Lobby_2970001407)", Some("1033")),
            ("VOICE skin 1041001 already speaks with skin 1041301's voice - nothing to change", Some("1041")), ("VOICE skin 1043001 now has the voice of skin 301 (1043301_HeroVoice) and the hair/cloth collision", Some("1043")),
            ("PORTRAIT (names of img_skin_1036002 are not in the item table; renaming the default portrait entry)", Some("1036")), ("PORTRAIT hero 1036: the default skin's lobby portrait is now the picture of skin 002 (img_skin_1036002)", Some("1036")),
            ("PORTRAIT skin 1035300 has no picture of its own (img_skin_1035300) - lobby portrait left unchanged", Some("1035")), ("PORTRAIT hero 1045 lobby portrait is now the picture of skin 800 (img_skin_1045800)", Some("1045")),
            ("VOICE state animations (walk, jump...) of skin 1036001: 1036002_HeroStateAnimData", Some("1036")), ("PORTRAIT item table: 13486 names, 1646 of them img_skin pictures", None), ("Tables in the mod: MarvelHeroSkinTable", None), ("MVP: using the saved game tables (the game has not changed)", None), ("MVP scene mod zMvpScenes_9999999_P updated in place (53 hero(es), 0.4s)", None)] {
            assert_eq!(table_line_hero(l).as_deref(), h, "{l}");
        }
        assert!(quiet_line("     skin 003 LikeBP does not reference the default - not needed") && quiet_line("     skin 500 ShowBP does not reference the default - not needed"));
        assert!(!quiet_line("BP  re-pointed 38 Blueprint files of 14 other skins") && !quiet_line("BQ  Cue_X: does not name the default - no copy needed") && !quiet_line("skin 003 LikeBP does not reference the default - not needed"));
    }
}
