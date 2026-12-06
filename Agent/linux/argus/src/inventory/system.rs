#![allow(dead_code)]

use anyhow::{Context, Result};
use nix::sys::utsname::uname;
use sysinfo::{Disks, Motherboard, Networks, System};
use tracing::info;

#[derive(Debug)]
pub struct SystemInfo {
    pub os: OperatingSystemInfo,
    pub kernel: KernelInfo,
    pub host: HostInfo,
    pub motherboard: MotherboardInfo,
    pub cpu: CpuInfo,
    pub memory: MemoryInfo,
    pub network: NetworkInfo,
    pub disk: Vec<DiskInfo>,
}

#[derive(Debug)]
pub struct OperatingSystemInfo {
    pub name: String,
    pub distro_id: String,
}

#[derive(Debug)]
pub struct KernelInfo {
    pub release: String,
    pub version: String,
    pub architecture: String,
}

#[derive(Debug)]
pub struct HostInfo {
    pub hostname: String,
    pub domain: String,
}

#[derive(Debug)]
pub struct MotherboardInfo {
    pub model: String,
    pub vendor: String,
    pub serial_number: String,
}

#[derive(Debug)]
pub struct CpuInfo {
    pub vendor: String,
    pub model: String,
    pub logical_cores: usize,
}

#[derive(Debug)]
pub struct MemoryInfo {
    pub total_ram_bytes: u64,
    pub total_swap_bytes: u64,
}

#[derive(Debug)]
pub struct NetworkInfo {
    pub interfaces: Vec<NetworkInterfaceInfo>,
}

#[derive(Debug)]
pub struct NetworkInterfaceInfo {
    pub name: String,
    pub mac_address: String,
    pub ip_addresses: Vec<String>,
    pub state: String,
}

#[derive(Debug)]
pub struct DiskInfo {
    pub total_space_bytes: u64,
    pub file_system: String,
}

impl SystemInfo {
    pub fn collect() -> Result<SystemInfo> {
        use std::fs;
        use sysinfo::{CpuRefreshKind, RefreshKind};

        let uname = uname().context("Failed to retrieve system information (uname)")?;

        let os_release = fs::read_to_string("/etc/os-release")?;
        let distro_id = os_release
            .lines()
            .find_map(|line| line.strip_prefix("ID="))
            .map(|val| val.trim_matches('"').to_string())
            .unwrap_or_default();

        let osinfo = OperatingSystemInfo {
            name: uname.sysname().to_string_lossy().into_owned(),
            distro_id,
        };

        let kernelinfo = KernelInfo {
            release: uname.release().to_string_lossy().into_owned(),
            version: uname.version().to_string_lossy().into_owned(),
            architecture: uname.machine().to_string_lossy().into_owned(),
        };

        let hostinfo = HostInfo {
            hostname: uname.nodename().to_string_lossy().into_owned(),
            domain: uname.domainname().to_string_lossy().into_owned(),
        };

        let motherboard =
            Motherboard::new().context("Failed to retrieve motherboard information")?;

        let motherboardinfo = MotherboardInfo {
            model: motherboard.name().unwrap_or_default(),
            vendor: motherboard.vendor_name().unwrap_or_default(),
            serial_number: motherboard.serial_number().unwrap_or_default(),
        };

        let sys = System::new_with_specifics(
            RefreshKind::nothing()
                .with_cpu(CpuRefreshKind::everything())
                .with_memory(sysinfo::MemoryRefreshKind::everything()),
        )
        .context("Failed to initialize system information")?;

        let cpuinfo = CpuInfo {
            vendor: sys
                .cpus()
                .first()
                .map(|cpu| cpu.vendor_id().to_string())
                .unwrap_or_default(),

            model: sys
                .cpus()
                .first()
                .map(|cpu| cpu.brand().to_string())
                .unwrap_or_default(),

            logical_cores: sys.cpus().len(),
        };

        let memoryinfo = MemoryInfo {
            total_ram_bytes: sys.total_memory(),
            total_swap_bytes: sys.total_swap(),
        };

        let networks = Networks::new_with_refreshed_list()
            .context("Failed to enumerate network interfaces")?;

        let interfaces = networks
            .iter()
            .map(|(name, data)| NetworkInterfaceInfo {
                name: name.to_string_lossy().into_owned(),

                mac_address: data.mac_address().to_string(),

                ip_addresses: data.ip_networks().iter().map(|ip| ip.to_string()).collect(),

                state: data.operational_state().to_string(),
            })
            .collect();

        let networkinfo = NetworkInfo { interfaces };

        let disks = Disks::new_with_refreshed_list().context("Failed to enumerate disks")?;

        let diskinfo: Vec<DiskInfo> = disks
            .iter()
            .map(|disk| DiskInfo {
                total_space_bytes: disk.total_space(),
                file_system: disk.file_system().to_string_lossy().into_owned(),
            })
            .collect();

        let info = SystemInfo {
            os: osinfo,
            kernel: kernelinfo,
            host: hostinfo,
            motherboard: motherboardinfo,
            cpu: cpuinfo,
            memory: memoryinfo,
            network: networkinfo,
            disk: diskinfo,
        };

        info!(
            "\n========== SYSTEM INFORMATION ==========\n{:#?}\n=========================================",
            info
        );

        Ok(info)
    }
}
