//! Read-only discovery of connected Linux DRM outputs and their DDC adapters.

use std::{
    fs, io,
    path::{Path, PathBuf},
};

pub(super) struct Connector {
    pub name: String,
    pub path: PathBuf,
    pub internal: bool,
    pub ddc_bus: Option<u32>,
}

pub(super) fn connected(root: &Path) -> io::Result<Vec<Connector>> {
    let entries = match fs::read_dir(root) {
        Ok(entries) => entries,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(error) => return Err(error),
    };
    let mut connectors = Vec::new();
    for entry in entries {
        let entry = entry?;
        let Ok(name) = entry.file_name().into_string() else {
            continue;
        };
        let Some((card, output)) = name.split_once('-') else {
            continue;
        };
        if card
            .strip_prefix("card")
            .and_then(|index| index.parse::<u32>().ok())
            .is_none()
        {
            continue;
        }
        let path = entry.path();
        match fs::read_to_string(path.join("status")) {
            Ok(status) if status.trim() == "connected" => {}
            Ok(_) => continue,
            Err(error) if error.kind() == io::ErrorKind::NotFound => continue,
            Err(error) => {
                eprintln!("Cannot read DRM connector status for '{name}': {error}");
                continue;
            }
        }

        let internal = ["eDP-", "LVDS-", "DSI-", "DPI-"]
            .iter()
            .any(|prefix| output.starts_with(prefix));
        let ddc_bus = if internal { None } else { connector_bus(&path) };
        connectors.push(Connector {
            name,
            path,
            internal,
            ddc_bus,
        });
    }
    connectors.sort_by(|a, b| a.name.cmp(&b.name));
    Ok(connectors)
}

fn connector_bus(connector: &Path) -> Option<u32> {
    if let Ok(ddc) = fs::read_link(connector.join("ddc")) {
        return bus_number(ddc.file_name()?.to_str()?);
    }
    // Some drivers expose the adapter as an i2c-N child of the connector.
    let mut buses = fs::read_dir(connector)
        .ok()?
        .flatten()
        .filter_map(|entry| bus_number(entry.file_name().to_str()?));
    let bus = buses.next()?;
    buses.next().is_none().then_some(bus)
}

fn bus_number(name: &str) -> Option<u32> {
    name.strip_prefix("i2c-")?.parse().ok()
}

pub(super) fn unique_ddc_bus(connectors: &[Connector], connector: &Connector) -> Option<u32> {
    let bus = connector.ddc_bus?;
    // A shared adapter cannot identify the physical display to which a write goes.
    let count = connectors
        .iter()
        .filter(|other| other.ddc_bus == Some(bus))
        .count();
    (count == 1).then_some(bus)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        os::unix::fs::symlink,
        time::{SystemTime, UNIX_EPOCH},
    };

    #[test]
    fn discovery_limits_ddc_to_unambiguous_connected_external_outputs() {
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let root =
            std::env::temp_dir().join(format!("brightness-drm-{}-{stamp}", std::process::id()));
        fs::create_dir(&root).unwrap();
        for (name, status) in [
            ("card0-eDP-1", "connected"),
            ("card0-HDMI-A-1", "disconnected"),
            ("card0-DP-1", "connected"),
            ("card0-DP-2", "connected"),
            ("card0-HDMI-A-2", "connected"),
        ] {
            fs::create_dir(root.join(name)).unwrap();
            fs::write(root.join(name).join("status"), status).unwrap();
        }
        for name in ["card0-DP-1", "card0-DP-2", "card0-eDP-1", "card0-HDMI-A-1"] {
            symlink("../../i2c-7", root.join(name).join("ddc")).unwrap();
        }
        fs::create_dir(root.join("card0-HDMI-A-2").join("i2c-12")).unwrap();
        let connectors = connected(&root).unwrap();
        fs::remove_dir_all(&root).unwrap();

        assert_eq!(connectors.len(), 4);
        assert!(
            connectors
                .iter()
                .all(|connector| connector.path == root.join(&connector.name))
        );
        assert_eq!(unique_ddc_bus(&connectors, &connectors[0]), None);
        assert_eq!(unique_ddc_bus(&connectors, &connectors[1]), None);
        assert_eq!(unique_ddc_bus(&connectors, &connectors[2]), Some(12));
        assert!(connectors[3].internal);
        assert_eq!(connectors[3].ddc_bus, None);
    }
}
