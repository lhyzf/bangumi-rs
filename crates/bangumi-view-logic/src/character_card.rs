//! Character cards omit the voice-actor line when no actors are listed. The model's
//! description helper also includes role names, which belong on a separate line.

use bangumi_core::models::Character;

/// The CV line's text, or `None` when the character has no credited actor.
///
/// `Some` is the model's `CV：A、B` wording for a non-empty actor list.
pub fn actor_line(character: &Character) -> Option<String> {
    if character.actors.is_empty() {
        None
    } else {
        Some(character.actors_desc())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bangumi_core::models::MonoBase;

    fn character(role_name: &str, actors: &[&str]) -> Character {
        Character {
            role_name: role_name.to_string(),
            actors: actors
                .iter()
                .map(|name| MonoBase {
                    name: name.to_string(),
                    ..Default::default()
                })
                .collect(),
            ..Default::default()
        }
    }

    #[test]
    fn a_character_without_actors_has_no_cv_line() {
        let character = character("配角", &[]);
        assert_eq!(actor_line(&character), None);
    }

    #[test]
    fn actor_line_joins_names_with_an_ideographic_comma() {
        let character = character("主角", &["甲", "乙"]);
        assert_eq!(actor_line(&character), Some("CV：甲、乙".to_string()));
    }
}
