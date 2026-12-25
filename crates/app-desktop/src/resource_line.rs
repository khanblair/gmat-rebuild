//! Where a script creates a resource, for the line under the resource page's title.

/// The line, counting from 1, of the first `Create` command that names `name` with the type
/// `type_name`. Text after `%` is a comment.
pub(crate) fn created_line(script: &str, type_name: &str, name: &str) -> Option<usize> {
    script
        .lines()
        .position(|line| creates(line, type_name, name))
        .map(|index| index + 1)
}

fn creates(line: &str, type_name: &str, name: &str) -> bool {
    let code = line.split('%').next().unwrap_or_default();
    code.split(';').any(|command| {
        let mut words = command
            .split(|c: char| c.is_whitespace() || c == ',')
            .filter(|word| !word.is_empty());
        words.next() == Some("Create")
            && words.next() == Some(type_name)
            // An array is created as `Name[2,3]`.
            && words.any(|word| word.split('[').next() == Some(name))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const SCRIPT: &str = "% Create Spacecraft Old;\nCreate Spacecraft Sat;\n\
        Create ImpulsiveBurn TOI, GOI;\nCreate Array Grid[2,3];";

    #[test]
    fn the_line_of_the_create_command_is_found() {
        assert_eq!(created_line(SCRIPT, "Spacecraft", "Sat"), Some(2));
        assert_eq!(created_line(SCRIPT, "ImpulsiveBurn", "GOI"), Some(3));
        assert_eq!(created_line(SCRIPT, "Array", "Grid"), Some(4));
    }

    #[test]
    fn a_comment_or_another_type_does_not_count() {
        assert_eq!(created_line(SCRIPT, "Spacecraft", "Old"), None);
        assert_eq!(created_line(SCRIPT, "ChemicalTank", "Sat"), None);
    }
}
