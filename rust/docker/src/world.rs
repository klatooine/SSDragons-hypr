//! What Docker has, out of its JSON. What is missing stays empty: each version says a little
//! more or a little less, and writes `null` where there is nothing.

use std::collections::{BTreeMap, BTreeSet};

use serde::Deserialize;
use serde_json::Value;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum State {
    Running,
    Unhealthy,
    Restarting,
    Paused,
    Created,
    /// With the number it ended with: 0 is fine.
    Ended(i64),
}

impl State {
    pub fn is_on(self) -> bool {
        matches!(self, Self::Running | Self::Unhealthy | Self::Restarting | Self::Paused)
    }

    pub fn is_bad(self) -> bool {
        matches!(self, Self::Unhealthy | Self::Restarting) || self.failed()
    }

    /// Ended on its own and badly. 137 and 143 are those of one that was told to stop.
    pub fn failed(self) -> bool {
        matches!(self, Self::Ended(n) if !matches!(n, 0 | 137 | 143))
    }
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct Port {
    /// The one of this computer, if it is published.
    pub outside: Option<u16>,
    pub inside: u16,
    pub kind: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Container {
    pub id: String,
    pub name: String,
    pub image: String,
    pub image_id: String,
    pub state: State,
    pub created: i64,
    pub ports: Vec<Port>,
    /// Of Compose. Empty: it goes on its own.
    pub project: String,
    pub networks: Vec<String>,
    pub volumes: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Image {
    pub id: String,
    /// Empty: it lost its name to a newer one.
    pub names: Vec<String>,
    pub size: u64,
    pub created: i64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Volume {
    pub name: String,
    pub driver: String,
    pub folder: String,
    pub project: String,
    pub created: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Network {
    pub id: String,
    pub name: String,
    pub driver: String,
    pub subnets: Vec<String>,
    pub gateways: Vec<String>,
    pub internal: bool,
    pub project: String,
    pub created: String,
}

impl Network {
    /// Those that Docker brings cannot be removed.
    pub fn is_docker_s(&self) -> bool {
        matches!(self.name.as_str(), "bridge" | "host" | "none")
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct World {
    pub containers: Vec<Container>,
    pub images: Vec<Image>,
    pub volumes: Vec<Volume>,
    pub networks: Vec<Network>,
}

fn text(v: &Value) -> String {
    v.as_str().unwrap_or_default().to_owned()
}

fn list(v: &Value) -> &[Value] {
    v.as_array().map_or(&[], Vec::as_slice)
}

fn texts(v: &Value) -> Vec<String> {
    list(v).iter().filter_map(Value::as_str).map(str::to_owned).collect()
}

/// The start of it, as Docker shows it: `sha256:850f8d5ddea5...` is `850f8d5ddea5`.
pub fn short(id: &str) -> &str {
    let id = id.strip_prefix("sha256:").unwrap_or(id);
    id.get(..12).unwrap_or(id)
}

fn project(labels: &Value) -> String {
    text(&labels["com.docker.compose.project"])
}

/// `Exited (3) 5 minutes ago`
fn ended_with(status: &str) -> i64 {
    status.split_once('(').and_then(|(_, rest)| rest.split_once(')')).and_then(|(n, _)| n.parse().ok()).unwrap_or(0)
}

impl Container {
    fn of(v: &Value) -> Self {
        let status = text(&v["Status"]);
        let state = match v["State"].as_str().unwrap_or_default() {
            "running" if status.contains("(unhealthy)") => State::Unhealthy,
            "running" => State::Running,
            "restarting" => State::Restarting,
            "paused" => State::Paused,
            "created" => State::Created,
            _ => State::Ended(ended_with(&status)),
        };
        // The same one comes twice, for IPv4 and IPv6.
        let port = |p: &Value| Some(Port { outside: p["PublicPort"].as_u64().and_then(|n| n.try_into().ok()), inside: p["PrivatePort"].as_u64()?.try_into().ok()?, kind: text(&p["Type"]) });
        let ports: BTreeSet<Port> = list(&v["Ports"]).iter().filter_map(port).collect();
        let id = text(&v["Id"]);
        let name = texts(&v["Names"]).into_iter().map(|n| n.trim_start_matches('/').to_owned()).find(|n| !n.contains('/'));
        Self {
            name: name.unwrap_or_else(|| short(&id).to_owned()),
            image: text(&v["Image"]),
            image_id: text(&v["ImageID"]),
            state,
            created: v["Created"].as_i64().unwrap_or(0),
            ports: ports.into_iter().collect(),
            project: project(&v["Labels"]),
            networks: v["NetworkSettings"]["Networks"].as_object().map(|n| n.keys().cloned().collect()).unwrap_or_default(),
            volumes: list(&v["Mounts"]).iter().filter(|m| m["Type"] == "volume").map(|m| text(&m["Name"])).collect(),
            id,
        }
    }

    /// `postgres:alpine`, and not its whole number when its name was taken by a newer one.
    pub fn image_name(&self) -> &str {
        if self.image.starts_with("sha256:") { short(&self.image) } else { &self.image }
    }
}

impl World {
    pub fn of(v: &Value) -> Self {
        let mut containers: Vec<_> = list(&v["containers"]).iter().map(Container::of).collect();
        // Those of a project together; those on their own, at the end.
        containers.sort_by(|a, b| (a.project.is_empty(), &a.project, &a.name).cmp(&(b.project.is_empty(), &b.project, &b.name)));
        let image = |v: &Value| Image {
            id: text(&v["Id"]),
            names: texts(&v["RepoTags"]).into_iter().filter(|n| n != "<none>:<none>").collect(),
            size: v["Size"].as_u64().unwrap_or(0),
            created: v["Created"].as_i64().unwrap_or(0),
        };
        let mut images: Vec<_> = list(&v["images"]).iter().map(image).collect();
        images.sort_by(|a, b| (a.names.is_empty(), &a.names, &a.id).cmp(&(b.names.is_empty(), &b.names, &b.id)));
        let volume = |v: &Value| Volume { name: text(&v["Name"]), driver: text(&v["Driver"]), folder: text(&v["Mountpoint"]), project: project(&v["Labels"]), created: text(&v["CreatedAt"]) };
        let mut volumes: Vec<_> = list(&v["volumes"]).iter().map(volume).collect();
        volumes.sort_by(|a, b| a.name.cmp(&b.name));
        let network = |v: &Value| {
            let of = |key: &str| list(&v["IPAM"]["Config"]).iter().map(|c| text(&c[key])).filter(|t| !t.is_empty()).collect();
            Network {
                id: text(&v["Id"]),
                name: text(&v["Name"]),
                driver: text(&v["Driver"]),
                subnets: of("Subnet"),
                gateways: of("Gateway"),
                internal: v["Internal"] == true,
                project: project(&v["Labels"]),
                created: text(&v["Created"]),
            }
        };
        let mut networks: Vec<_> = list(&v["networks"]).iter().map(network).collect();
        networks.sort_by(|a, b| (a.is_docker_s(), &a.name).cmp(&(b.is_docker_s(), &b.name)));
        Self { containers, images, volumes, networks }
    }

    pub fn with_image<'a>(&'a self, i: &'a Image) -> impl Iterator<Item = &'a Container> {
        self.containers.iter().filter(move |c| c.image_id == i.id)
    }

    pub fn with_volume<'a>(&'a self, name: &'a str) -> impl Iterator<Item = &'a Container> {
        self.containers.iter().filter(move |c| c.volumes.iter().any(|v| v == name))
    }

    pub fn with_network<'a>(&'a self, name: &'a str) -> impl Iterator<Item = &'a Container> {
        self.containers.iter().filter(move |c| c.networks.iter().any(|n| n == name))
    }

    pub fn of_project<'a>(&'a self, name: &'a str) -> impl Iterator<Item = &'a Container> {
        self.containers.iter().filter(move |c| c.project == name)
    }
}

/// What things take up, in bytes: all of it, and what would be freed by throwing away what
/// nobody uses.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Space {
    pub images: (u64, u64),
    /// What they wrote outside their volumes.
    pub containers: (u64, u64),
    pub volumes: (u64, u64),
    pub build: (u64, u64),
    /// That of each volume.
    pub each: BTreeMap<String, u64>,
}

impl Space {
    pub fn of(v: &Value, world: &World) -> Self {
        let number = |v: &Value| v.as_u64().unwrap_or(0);
        let mut s = Self::default();
        for i in list(&v["Images"]) {
            let used = world.containers.iter().any(|c| i["Id"] == c.image_id.as_str());
            if !used {
                // What it shares with others stays with them.
                s.images.1 += number(&i["Size"]).saturating_sub(number(&i["SharedSize"]));
            }
        }
        s.images.0 = number(&v["LayersSize"]).max(s.images.1);
        for c in list(&v["Containers"]) {
            s.containers.0 += number(&c["SizeRw"]);
            if !matches!(c["State"].as_str(), Some("running" | "paused" | "restarting")) {
                s.containers.1 += number(&c["SizeRw"]);
            }
        }
        for v in list(&v["Volumes"]) {
            let (name, size) = (text(&v["Name"]), number(&v["UsageData"]["Size"]));
            s.volumes.0 += size;
            if world.with_volume(&name).next().is_none() {
                s.volumes.1 += size;
            }
            s.each.insert(name, size);
        }
        for b in list(&v["BuildCache"]).iter().filter(|b| b["Shared"] != true) {
            s.build.0 += number(&b["Size"]);
            if b["InUse"] != true {
                s.build.1 += number(&b["Size"]);
            }
        }
        s
    }
}

/// What a container is using, as Docker counts it: since it started.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize)]
pub struct Load {
    cpu: u64,
    system: u64,
    cpus: u64,
    pub memory: u64,
    /// That of the whole computer, if it has none of its own.
    pub limit: u64,
    pub down: u64,
    pub up: u64,
}

impl Load {
    /// Since the time before, as "docker stats" says it: 100 is a whole processor.
    #[expect(clippy::cast_precision_loss, reason = "it is only to be drawn")]
    pub fn cpu(&self, before: &Self) -> f32 {
        let (used, all) = (self.cpu.saturating_sub(before.cpu), self.system.saturating_sub(before.system));
        if all == 0 { 0.0 } else { (used as f64 / all as f64 * self.cpus as f64 * 100.0) as f32 }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Mount {
    /// The name of the volume, or the folder of this computer.
    pub from: String,
    pub to: String,
    pub read_only: bool,
}

/// All about a container.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Details {
    pub id: String,
    pub command: String,
    pub started: String,
    pub ended: String,
    pub failed: String,
    /// `no`, `always`, `unless-stopped`, `on-failure`.
    pub restart: String,
    pub variables: Vec<(String, String)>,
    pub mounts: Vec<Mount>,
    pub networks: Vec<(String, String)>,
}

impl Details {
    pub fn of(v: &Value) -> Self {
        let words = std::iter::once(text(&v["Path"])).chain(texts(&v["Args"]));
        let moment = |v: &Value| Some(text(v)).filter(|t| !t.starts_with("0001")).unwrap_or_default();
        let mut variables: Vec<_> = texts(&v["Config"]["Env"]).iter().map(|e| e.split_once('=').unwrap_or((e, ""))).map(|(a, b)| (a.to_owned(), b.to_owned())).collect();
        variables.sort();
        let mount = |m: &Value| Mount { from: text(if m["Type"] == "volume" { &m["Name"] } else { &m["Source"] }), to: text(&m["Destination"]), read_only: m["RW"] == false };
        let networks = v["NetworkSettings"]["Networks"].as_object();
        Self {
            id: text(&v["Id"]),
            command: words.map(|w| w.split_whitespace().collect::<Vec<_>>().join(" ")).collect::<Vec<_>>().join(" "),
            started: moment(&v["State"]["StartedAt"]),
            ended: moment(&v["State"]["FinishedAt"]),
            failed: text(&v["State"]["Error"]),
            restart: text(&v["HostConfig"]["RestartPolicy"]["Name"]),
            variables,
            mounts: list(&v["Mounts"]).iter().map(mount).collect(),
            networks: networks.into_iter().flatten().map(|(name, n)| (name.clone(), text(&n["IPAddress"]))).collect(),
        }
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn world() -> World {
        World::of(&json!({
            "containers": [
                { "Id": "c3", "Names": ["/alone"], "Image": "busybox", "ImageID": "sha256:i1", "State": "exited", "Status": "Exited (3) 2 hours ago", "Ports": [], "Labels": {}, "Mounts": [] },
                { "Id": "c1", "Names": ["/web/db", "/shop-db-1"], "Image": "postgres", "ImageID": "sha256:i2", "State": "running", "Status": "Up 2 hours (unhealthy)",
                  "Ports": [{ "PrivatePort": 5432, "Type": "tcp" }, { "IP": "0.0.0.0", "PrivatePort": 80, "PublicPort": 8080, "Type": "tcp" }, { "IP": "::", "PrivatePort": 80, "PublicPort": 8080, "Type": "tcp" }],
                  "Labels": { "com.docker.compose.project": "shop" }, "Mounts": [{ "Type": "volume", "Name": "data" }, { "Type": "bind", "Source": "/x" }],
                  "NetworkSettings": { "Networks": { "shop_default": {} } } },
            ],
            "images": [{ "Id": "sha256:i0", "RepoTags": null, "Size": 5 }, { "Id": "sha256:i1", "RepoTags": ["busybox:latest"], "Size": 7 }],
            "volumes": null,
            "networks": [{ "Id": "n0", "Name": "bridge", "IPAM": { "Config": null } }, { "Id": "n1", "Name": "shop_default", "IPAM": { "Config": [{ "Subnet": "172.18.0.0/16", "Gateway": "172.18.0.1" }] } }],
        }))
    }

    #[test]
    fn reads_what_there_is() {
        let w = world();
        let [db, alone] = &w.containers[..] else { panic!() };
        assert_eq!((db.name.as_str(), db.state, db.project.as_str()), ("shop-db-1", State::Unhealthy, "shop"));
        assert_eq!(db.ports.iter().map(|p| (p.outside, p.inside)).collect::<Vec<_>>(), [(None, 5432), (Some(8080), 80)]);
        assert_eq!(alone.state, State::Ended(3));
        assert!(alone.state.is_bad() && !State::Ended(143).is_bad());
        assert_eq!((w.with_volume("data").count(), w.with_network("shop_default").count(), w.with_image(&w.images[0]).count()), (1, 1, 1));
        // The one without a name goes last, and so does what Docker brings.
        assert!(w.images[1].names.is_empty() && w.networks[1].is_docker_s());
        assert_eq!(w.networks[0].subnets, ["172.18.0.0/16"]);
    }

    #[test]
    fn what_would_be_freed() {
        let df = json!({
            "LayersSize": 100,
            "Images": [{ "Id": "sha256:i0", "Size": 50, "SharedSize": 10 }, { "Id": "sha256:i1", "Size": 60, "SharedSize": 10 }],
            "Containers": [{ "State": "running", "SizeRw": 4 }, { "State": "exited", "SizeRw": 3 }, { "State": "exited" }],
            "Volumes": [{ "Name": "data", "UsageData": { "Size": 9 } }, { "Name": "old", "UsageData": { "Size": 2 } }, { "Name": "far", "UsageData": { "Size": -1 } }],
            "BuildCache": null,
        });
        let s = Space::of(&df, &world());
        assert_eq!((s.images, s.containers, s.volumes, s.build), ((100, 40), (7, 3), (11, 2), (0, 0)));
    }

    #[test]
    fn a_whole_processor_is_a_hundred() {
        let (a, b) = (Load { cpu: 0, system: 0, cpus: 4, ..Load::default() }, Load { cpu: 50, system: 400, cpus: 4, ..Load::default() });
        assert!((b.cpu(&a) - 50.0).abs() < 0.01 && b.cpu(&b).abs() < 0.01);
    }
}
