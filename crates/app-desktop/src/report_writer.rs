//! Which `ReportFile` of the mission wrote a report: the one whose `Filename`, as the script sets
//! it, names the same file. A `Filename` the script does not set is not guessed.

use crate::resource_ops::ResourceRecord;

/// The only `ReportFile` whose `Filename` in `script` is the file `report`, or `None` when none
/// or more than one is.
pub(crate) fn writer_of<'a>(
    records: &'a [ResourceRecord],
    script: &str,
    report: &str,
) -> Option<&'a str> {
    let mut writers = records
        .iter()
        .filter(|record| record.type_name == "ReportFile")
        .filter(|record| file_name_set_for(script, &record.name) == Some(report))
        .map(|record| record.name.as_str());
    let writer = writers.next()?;
    writers.next().is_none().then_some(writer)
}

/// The file name, without folders, that the last `name.Filename = ...` line of `script` sets.
fn file_name_set_for<'a>(script: &'a str, name: &str) -> Option<&'a str> {
    script.lines().rev().find_map(|line| {
        let line = line.trim_start();
        let line = line.strip_prefix("GMAT ").unwrap_or(line).trim_start();
        let value = line
            .strip_prefix(name)?
            .strip_prefix(".Filename")?
            .trim_start()
            .strip_prefix('=')?
            .trim_start();
        let value = match value.strip_prefix('\'') {
            Some(quoted) => quoted.split_once('\'')?.0,
            None => value.split([';', '%']).next()?.trim(),
        };
        value.rsplit(['/', '\\']).next()
    })
}

#[cfg(test)]
mod tests {
    use super::writer_of;
    use crate::resource_ops::ResourceRecord;

    fn record(name: &str, type_name: &str) -> ResourceRecord {
        ResourceRecord {
            name: name.to_owned(),
            type_name: type_name.to_owned(),
            include: None,
        }
    }

    #[test]
    fn only_the_one_report_file_that_names_the_file_wrote_it() {
        let records = [
            record("Report1", "ReportFile"),
            record("Report2", "ReportFile"),
            record("Sat", "Spacecraft"),
        ];
        let script = "GMAT Report1.Filename = './out/state.txt';\n\
                      Report2.Filename = other.txt; % note\n";

        assert_eq!(writer_of(&records, script, "state.txt"), Some("Report1"));
        assert_eq!(writer_of(&records, script, "other.txt"), Some("Report2"));
        assert_eq!(writer_of(&records, script, "missing.txt"), None);
        let both = "Report1.Filename = 'a.txt';\nReport2.Filename = 'a.txt';\n";
        assert_eq!(writer_of(&records, both, "a.txt"), None);
    }
}
