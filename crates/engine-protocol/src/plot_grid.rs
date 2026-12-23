//! Payloads of the ground track and data display plot kinds (frames 7 to 9).
//!
//! A `null` number decodes to NaN, which means a gap, not zero. A `null` limit
//! decodes to NaN too, and the app treats it as no bound on that side. Sizes are
//! not checked here: the run store keeps each frame within its bounds and counts
//! what it drops.

use serde::{Deserialize, Deserializer, Serialize, Serializer};

use crate::types::{deserialize_plot_f64, serialize_plot_f64};

/// One satellite's position in a ground track point, in degrees.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct GroundSatellite {
    /// The satellite's index from 0, in GMAT's satellite order.
    pub object_index: u64,
    #[serde(
        deserialize_with = "deserialize_plot_f64",
        serialize_with = "serialize_plot_f64"
    )]
    pub longitude_deg: f64,
    #[serde(
        deserialize_with = "deserialize_plot_f64",
        serialize_with = "serialize_plot_f64"
    )]
    pub latitude_deg: f64,
}

/// One ground track update: the epoch and the position of each satellite.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct GroundTrackPoint {
    #[serde(
        deserialize_with = "deserialize_plot_f64",
        serialize_with = "serialize_plot_f64"
    )]
    pub epoch: f64,
    pub satellites: Vec<GroundSatellite>,
    #[serde(default)]
    pub satellites_truncated: bool,
}

/// One cell of a data display snapshot.
///
/// `reading` is NaN when the value is not a finite number. A limit is NaN when
/// it is not set on that side.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DisplayCell {
    pub row: u64,
    pub col: u64,
    pub label: String,
    pub value: String,
    #[serde(
        deserialize_with = "deserialize_plot_f64",
        serialize_with = "serialize_plot_f64"
    )]
    pub reading: f64,
    #[serde(
        deserialize_with = "deserialize_plot_pair",
        serialize_with = "serialize_plot_pair"
    )]
    pub warn_limits: [f64; 2],
    #[serde(
        deserialize_with = "deserialize_plot_pair",
        serialize_with = "serialize_plot_pair"
    )]
    pub crit_limits: [f64; 2],
    #[serde(deserialize_with = "deserialize_color")]
    pub text_color: [u8; 3],
    #[serde(deserialize_with = "deserialize_color")]
    pub background_color: [u8; 3],
}

/// One full snapshot of a data display grid. Only non-empty cells are listed.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DisplaySnapshot {
    pub cells: Vec<DisplayCell>,
    #[serde(default)]
    pub cells_truncated: bool,
    #[serde(default)]
    pub text_truncated: bool,
}

fn deserialize_plot_pair<'de, D>(deserializer: D) -> Result<[f64; 2], D::Error>
where
    D: Deserializer<'de>,
{
    let [low, high] = <[Option<f64>; 2]>::deserialize(deserializer)?;
    Ok([low.unwrap_or(f64::NAN), high.unwrap_or(f64::NAN)])
}

fn serialize_plot_pair<S>(values: &[f64; 2], serializer: S) -> Result<S::Ok, S::Error>
where
    S: Serializer,
{
    let mapped = [
        values[0].is_finite().then_some(values[0]),
        values[1].is_finite().then_some(values[1]),
    ];
    mapped.serialize(serializer)
}

/// Reads an RGB colour. A channel above 255 is cut to 255, because the host only
/// sends 0 to 255 and a colour must not end the run.
fn deserialize_color<'de, D>(deserializer: D) -> Result<[u8; 3], D::Error>
where
    D: Deserializer<'de>,
{
    let channels = <[u64; 3]>::deserialize(deserializer)?;
    Ok(channels.map(|channel| u8::try_from(channel).unwrap_or(u8::MAX)))
}
