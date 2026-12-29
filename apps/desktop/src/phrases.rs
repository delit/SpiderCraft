//! Which languages' common texts the checks look for. The settings hold the texts themselves, so
//! that any of them can be changed; a language is chosen when most of its texts are there.

use crate::i18n::Language;
use spidercraft_core::CrawlConfig;
use spidercraft_core::rules::{Lang, Phrases, phrases, together};

/// The three lists, as they are in the fields of the settings: a text on each line.
pub struct Lists<'a> {
    pub links: &'a mut String,
    pub not_found: &'a mut String,
    pub filler: &'a mut String,
}

type Kind = fn(&Phrases) -> &'static [&'static str];
const KINDS: [Kind; 3] = [|p| p.links, |p| p.not_found, |p| p.filler];

fn lines(text: &str) -> Vec<&str> {
    let all = text.lines().map(str::trim);
    all.filter(|l| !l.is_empty()).collect()
}

impl Lists<'_> {
    fn each(&mut self) -> [(&mut String, Kind); 3] {
        let [links, not_found, filler] = KINDS;
        [
            (&mut *self.links, links),
            (&mut *self.not_found, not_found),
            (&mut *self.filler, filler),
        ]
    }

    /// Whether more than half of the texts that only this language has are in the lists.
    pub fn has(&mut self, lang: Lang) -> bool {
        let others: Vec<Lang> = Lang::ALL.into_iter().filter(|l| *l != lang).collect();
        let (mut there, mut all) = (0, 0);
        for (text, kind) in self.each() {
            let (now, others) = (lines(text), together(&others, kind));
            for own in kind(&phrases(lang)) {
                if !others.iter().any(|o| o == own) {
                    all += 1;
                    there += usize::from(now.contains(own));
                }
            }
        }
        2 * there > all
    }

    /// Add the texts of a language, or take away those that no other chosen language has. What
    /// someone has written is kept.
    pub fn choose(&mut self, lang: Lang, on: bool) {
        let kept: Vec<Lang> = (Lang::ALL.into_iter())
            .filter(|l| *l != lang && self.has(*l))
            .collect();
        for (text, kind) in self.each() {
            let own = kind(&phrases(lang));
            let kept = together(&kept, kind);
            let mut now = lines(text);
            if on {
                let new: Vec<&str> = own.iter().copied().filter(|t| !now.contains(t)).collect();
                now.extend(new);
            } else {
                now.retain(|t| !own.contains(t) || kept.iter().any(|k| k == t));
            }
            *text = now.join("\n");
        }
    }

    /// When the lists are just as they were given for one language, give those of another. Used
    /// when the language of SpiderCraft changes.
    pub fn follow(&mut self, from: Lang, to: Lang) {
        let untouched =
            (self.each().into_iter()).all(|(text, kind)| lines(text) == kind(&phrases(from)));
        if untouched {
            for (text, kind) in self.each() {
                *text = kind(&phrases(to)).join("\n");
            }
        }
    }
}

/// Look for the common texts of this language only.
pub fn only(cfg: &mut CrawlConfig, lang: Lang) {
    cfg.checks.non_descriptive_anchors = together(&[lang], |p| p.links);
    cfg.checks.soft_404_phrases = together(&[lang], |p| p.not_found);
    cfg.content.placeholder_phrases = together(&[lang], |p| p.filler);
}

/// The standard settings for crawling, with the texts of SpiderCraft's language.
pub fn standard(language: Language) -> CrawlConfig {
    let mut cfg = CrawlConfig::default();
    only(&mut cfg, language.resolve());
    cfg
}

/// Lists that are as they were given before 2026-12-29, with English and Swedish for everyone,
/// become those of SpiderCraft's language. Lists that someone has changed are kept.
pub fn update(cfg: &mut CrawlConfig, language: Language) {
    let same = |now: &[String], old: &str| now.iter().map(String::as_str).eq(old.split('|'));
    if same(&cfg.checks.non_descriptive_anchors, OLD_LINKS)
        && same(&cfg.checks.soft_404_phrases, OLD_NOT_FOUND)
        && same(&cfg.content.placeholder_phrases, OLD_FILLER)
    {
        only(cfg, language.resolve());
    }
}

const OLD_LINKS: &str = "click here|click|here|read more|more|learn more|more info|\
    more information|this page|this link|link|see more|continue|continue reading|details|go|\
    klicka här|klicka|här|läs mer|läs mer här|mer|mer info|mer information|se mer|visa mer|\
    denna sida|den här sidan|länk|fortsätt|fortsätt läsa|detaljer";
const OLD_NOT_FOUND: &str = "page not found|404 not found|error 404|404 error|\
    page cannot be found|page can't be found|page could not be found|page doesn't exist|\
    page does not exist|sidan hittades inte|sidan kunde inte hittas|sidan kan inte hittas|\
    sidan finns inte|hittar inte sidan|hittade inte sidan";
const OLD_FILLER: &str = "lorem ipsum|dolor sit amet";

#[cfg(test)]
mod tests {
    use super::*;

    fn old(text: &str) -> Vec<String> {
        text.split('|').map(str::to_string).collect()
    }

    #[test]
    fn languages_are_added_and_taken_away() {
        let (mut links, mut not_found, mut filler) = <(String, String, String)>::default();
        let mut l = Lists {
            links: &mut links,
            not_found: &mut not_found,
            filler: &mut filler,
        };
        for lang in Lang::ALL {
            l.choose(lang, true);
            let chosen: Vec<Lang> = Lang::ALL.into_iter().filter(|x| l.has(*x)).collect();
            assert_eq!(chosen, [lang], "one language isn't taken for another");
            l.choose(lang, false);
            assert!(l.links.is_empty() && l.not_found.is_empty() && l.filler.is_empty());
        }
        l.choose(Lang::Sv, true);
        l.links.push_str("\nmin egen");
        l.choose(Lang::De, true);
        l.choose(Lang::Sv, false);
        assert!(l.has(Lang::De) && !l.has(Lang::Sv));
        assert!(lines(l.links).contains(&"min egen"));
        assert!(
            lines(l.filler).contains(&"lorem ipsum"),
            "German has it too"
        );
        // Changed lists stay as they are when SpiderCraft's language changes.
        l.follow(Lang::De, Lang::Fr);
        assert!(l.has(Lang::De));
    }

    #[test]
    fn lists_follow_the_language_until_changed() {
        let mut cfg = CrawlConfig::default();
        cfg.checks.non_descriptive_anchors = old(OLD_LINKS);
        cfg.checks.soft_404_phrases = old(OLD_NOT_FOUND);
        cfg.content.placeholder_phrases = old(OLD_FILLER);
        let mut changed = cfg.clone();
        update(&mut cfg, Language::Swedish);
        assert!(cfg == standard(Language::Swedish));
        assert!(
            !cfg.checks
                .non_descriptive_anchors
                .contains(&"click here".into())
        );
        changed.checks.soft_404_phrases.push("borta".into());
        let before = changed.clone();
        update(&mut changed, Language::Swedish);
        assert!(changed == before);
        let mut texts = [
            cfg.checks.non_descriptive_anchors.join("\n"),
            cfg.checks.soft_404_phrases.join("\n"),
            cfg.content.placeholder_phrases.join("\n"),
        ];
        let [links, not_found, filler] = &mut texts;
        let mut l = Lists {
            links,
            not_found,
            filler,
        };
        l.follow(Lang::Sv, Lang::Ko);
        assert!(l.has(Lang::Ko) && !l.has(Lang::Sv));
    }
}
