//! `forge docker resources`: the image, volume and network subcommands.

use clap::{Subcommand, ValueEnum};

use crate::support::container::WaitFlags;

#[derive(ValueEnum, Debug, Clone, Copy)]
pub enum Driver {
    Bridge,
    Overlay,
}

#[derive(Subcommand, Debug)]
pub enum DockerResCmd {
    /// A node's images.
    Images { node: String },
    /// A node's volumes.
    Volumes { node: String },
    /// A node's networks.
    Networks { node: String },
    /// Space used by images, containers, volumes and build cache.
    DiskUsage { node: String },
    /// Recent Docker events on a node.
    Events {
        node: String,
        /// How far back (seconds, at most one day).
        #[arg(long, default_value_t = 300)]
        since_secs: u32,
        /// Only these actions, e.g. `start,die,health_status` (repeat or
        /// separate with commas).
        #[arg(long, value_delimiter = ',')]
        event: Vec<String>,
        /// Only this container: its name, its service's name, or the start
        /// of its id.
        #[arg(long)]
        container: Option<String>,
    },
    /// Inspect, pull, push, tag, remove or prune images.
    #[command(subcommand)]
    Image(ImageCmd),
    /// Inspect, create, remove or prune volumes.
    #[command(subcommand)]
    Volume(VolumeCmd),
    /// Inspect, create, remove, connect or prune networks.
    #[command(subcommand)]
    Network(NetworkCmd),
}

#[derive(Subcommand, Debug)]
pub enum ImageCmd {
    /// An image's configuration and layers.
    Inspect { node: String, image: String },
    /// The layers an image was built from.
    History { node: String, image: String },
    /// Pull an image; private registries use the credentials added in Forge.
    Pull {
        node: String,
        image: String,
        #[command(flatten)]
        wait: WaitFlags,
    },
    /// Push an image to a registry added in Forge with pushes allowed.
    Push {
        node: String,
        image: String,
        #[command(flatten)]
        wait: WaitFlags,
    },
    /// Tag an image as `repo:tag`.
    Tag { node: String, image: String, repo: String, tag: String },
    /// Remove an image.
    Remove {
        node: String,
        image: String,
        #[arg(long)]
        force: bool,
        /// Accepted and ignored: a delete always asks for the name (`--yes` cannot skip it).
        #[arg(long, hide = true)]
        yes: bool,
    },
    /// Remove dangling images (`--all`: every unused image).
    Prune {
        node: String,
        #[arg(long)]
        all: bool,
        /// Accepted and ignored: a delete always asks for the name (`--yes` cannot skip it).
        #[arg(long, hide = true)]
        yes: bool,
    },
}

#[derive(Subcommand, Debug)]
pub enum VolumeCmd {
    /// A volume's driver, mount point and labels.
    Inspect { node: String, name: String },
    /// Create a named volume, optionally on an NFS or CIFS share.
    Create {
        node: String,
        name: String,
        #[arg(long = "label", value_name = "KEY=VALUE")]
        labels: Vec<String>,
        /// NFS server IP address (with --nfs-path).
        #[arg(long, requires = "nfs_path", conflicts_with = "cifs_server")]
        nfs_server: Option<String>,
        /// The NFS export, e.g. /exports/data.
        #[arg(long)]
        nfs_path: Option<String>,
        /// NFS version: 3, 4, 4.1 or 4.2.
        #[arg(long)]
        nfs_version: Option<String>,
        /// CIFS/SMB server (with --cifs-share).
        #[arg(long, requires = "cifs_share")]
        cifs_server: Option<String>,
        #[arg(long)]
        cifs_share: Option<String>,
        #[arg(long)]
        cifs_user: Option<String>,
        /// File holding the CIFS password (`-`: standard input).
        #[arg(long, value_name = "PATH")]
        cifs_password_file: Option<String>,
        /// Mount the share read-only.
        #[arg(long)]
        read_only: bool,
    },
    /// Remove a volume and its data.
    Remove {
        node: String,
        name: String,
        #[arg(long)]
        force: bool,
        /// Accepted and ignored: a delete always asks for the name (`--yes` cannot skip it).
        #[arg(long, hide = true)]
        yes: bool,
    },
    /// Remove unused volumes and their data.
    Prune {
        node: String,
        /// Accepted and ignored: a delete always asks for the name (`--yes` cannot skip it).
        #[arg(long, hide = true)]
        yes: bool,
    },
}

#[derive(Subcommand, Debug)]
pub enum NetworkCmd {
    /// A network's configuration and attached containers.
    Inspect { node: String, network: String },
    /// Create a bridge or overlay network.
    Create {
        node: String,
        name: String,
        #[arg(long, value_enum, default_value = "bridge")]
        driver: Driver,
        #[arg(long, value_name = "CIDR")]
        subnet: Option<String>,
        #[arg(long)]
        gateway: Option<String>,
        /// No outside access.
        #[arg(long)]
        internal: bool,
        /// Standalone containers may join (overlay).
        #[arg(long)]
        attachable: bool,
        #[arg(long = "label", value_name = "KEY=VALUE")]
        labels: Vec<String>,
    },
    /// Remove a network.
    Remove {
        node: String,
        network: String,
        /// Accepted and ignored: a delete always asks for the name (`--yes` cannot skip it).
        #[arg(long, hide = true)]
        yes: bool,
    },
    /// Attach a container to a network.
    Connect { node: String, network: String, container: String },
    /// Detach a container from a network.
    Disconnect {
        node: String,
        network: String,
        container: String,
        #[arg(long)]
        force: bool,
    },
    /// Remove unused networks.
    Prune {
        node: String,
        /// Accepted and ignored: a delete always asks for the name (`--yes` cannot skip it).
        #[arg(long, hide = true)]
        yes: bool,
    },
}
