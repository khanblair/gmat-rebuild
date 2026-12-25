//! Units of solver goals, variables and form fields. Only units the code already knows are
//! given: the ones GMAT prints for the same quantity in a command summary, and km/s for the
//! elements of an impulsive burn. Anything else has none.

/// The unit of a goal such as `Sat.Earth.RMAG`, by the last part of its name.
pub(crate) fn goal_unit(name: &str) -> Option<&'static str> {
    match name.rsplit('.').next()? {
        "X" | "Y" | "Z" | "SMA" | "RMAG" => Some("km"),
        "VX" | "VY" | "VZ" | "VMAG" => Some("km/s"),
        "INC" | "RAAN" | "AOP" | "TA" => Some("deg"),
        _ => None,
    }
}

/// The title and unit of a solver variable's figure. An element of an impulsive burn that
/// `script` creates is titled by the burn, with the element added when the solver varies more
/// than one element of that burn, and is in km/s. Other names stay as they are, with no unit.
pub(crate) fn figure_title(
    name: &str,
    all: &[&str],
    script: Option<&str>,
) -> (String, Option<&'static str>) {
    let Some(burn) = burn_of(name, script) else {
        return (name.to_owned(), None);
    };
    let varied = all
        .iter()
        .filter(|other| burn_of(other, script) == Some(burn));
    let title = if varied.count() > 1 {
        name.replacen('.', " ", 1)
    } else {
        burn.to_owned()
    };
    (title, Some("km/s"))
}

/// The burn whose element `name` is, when `script` creates it as an impulsive burn.
fn burn_of<'a>(name: &'a str, script: Option<&str>) -> Option<&'a str> {
    let (burn, element) = name.split_once('.')?;
    let is_element = matches!(element, "Element1" | "Element2" | "Element3");
    let is_burn = script.is_some_and(|script| creates(script, "ImpulsiveBurn", burn));
    (is_element && is_burn).then_some(burn)
}

/// True when a `Create` line of `script` makes `name` with the type `kind`.
pub(crate) fn creates(script: &str, kind: &str, name: &str) -> bool {
    script.lines().any(|line| {
        let code = line.split('%').next().unwrap_or_default();
        let mut words = code.split([' ', '\t', ',', ';']).filter(|w| !w.is_empty());
        words.next() == Some("Create")
            && words.next() == Some(kind)
            && words.any(|word| word == name)
    })
}

#[cfg(test)]
mod tests {
    use super::{figure_title, goal_unit};

    #[test]
    fn units_are_given_only_where_they_are_known() {
        assert_eq!(goal_unit("Sat.Earth.RMAG"), Some("km"));
        assert_eq!(goal_unit("Sat.ECC"), None);
        assert_eq!(goal_unit("Sat.Q1"), None);
    }

    #[test]
    fn only_an_element_of_an_impulsive_burn_is_in_km_per_second() {
        let script = "Create ImpulsiveBurn TOI, GOI;\nCreate FiniteBurn Engine;\n";
        let script = Some(script);
        let one = ["GOI.Element1", "TOI.Element1"];
        assert_eq!(
            figure_title("GOI.Element1", &one, script),
            ("GOI".to_owned(), Some("km/s"))
        );
        let two = ["GOI.Element1", "GOI.Element3"];
        assert_eq!(
            figure_title("GOI.Element3", &two, script),
            ("GOI Element3".to_owned(), Some("km/s"))
        );
        for (name, script) in [
            ("Engine.Element1", script),
            ("TOI.Element1", None),
            ("Sat.SMA", script),
        ] {
            assert_eq!(figure_title(name, &[name], script), (name.to_owned(), None));
        }
    }
}
