use std::sync::{Arc, RwLock};
use std::thread;
use std::time::Duration;
use sysinfo::{Disks, System};

#[derive(Debug, Clone, Default)]
pub struct MetricsSnapshot {
    pub cpu_usage: f32,
    pub cpu_temp: f32,
    pub gpu_usage: f32,
    pub gpu_temp: f32,
    pub ram_used: u64,
    pub ram_total: u64,
    pub disk_used: u64,
    pub disk_total: u64,
}

pub struct Monitor {
    snapshot: Arc<RwLock<MetricsSnapshot>>,
}

impl Monitor {
    pub fn new() -> Self {
        Self {
            snapshot: Arc::new(RwLock::new(MetricsSnapshot::default())),
        }
    }

    pub fn snapshot(&self) -> &Arc<RwLock<MetricsSnapshot>> {
        &self.snapshot
    }

    pub fn start(&self) {
        let snapshot = self.snapshot.clone();
        thread::spawn(move || {
            let mut sys = System::new_all();
            let mut disks = Disks::new_with_refreshed_list();
            let wmi_con = init_wmi().ok();
            let nvml = nvml_wrapper::Nvml::init().ok();

            loop {
                sys.refresh_all();
                disks.refresh(true);

                let mut snap = snapshot.write().unwrap();

                snap.cpu_usage = sys.global_cpu_usage();

                snap.ram_used = sys.used_memory();
                snap.ram_total = sys.total_memory();

                let mut disk_total = 0u64;
                let mut disk_avail = 0u64;
                for disk in disks.list() {
                    let kind = disk.kind();
                    if kind == sysinfo::DiskKind::HDD || kind == sysinfo::DiskKind::SSD {
                        disk_total += disk.total_space();
                        disk_avail += disk.available_space();
                    }
                }
                if disk_total > 0 {
                    snap.disk_total = disk_total;
                    snap.disk_used = disk_total - disk_avail;
                }

                if let Some(ref con) = wmi_con {
                    snap.cpu_temp = query_cpu_temp(con).unwrap_or(0.0);
                }

                if let Some(ref nvml) = nvml {
                    if let Ok(dev) = nvml.device_by_index(0) {
                        if let Ok(util) = dev.utilization_rates() {
                            snap.gpu_usage = util.gpu as f32;
                        }
                        if let Ok(temp) = dev.temperature(
                            nvml_wrapper::enum_wrappers::device::TemperatureSensor::Gpu,
                        ) {
                            snap.gpu_temp = temp as f32;
                        }
                    }
                }

                drop(snap);
                thread::sleep(Duration::from_millis(500));
            }
        });
    }
}

fn init_wmi() -> Result<wmi::WMIConnection, String> {
    let com = wmi::COMLibrary::new().map_err(|e| format!("COM: {}", e))?;
    wmi::WMIConnection::new(com).map_err(|e| format!("WMI: {}", e))
}

fn query_cpu_temp(wmi_con: &wmi::WMIConnection) -> Result<f32, String> {
    use std::collections::HashMap;
    let results: Vec<HashMap<String, wmi::Variant>> = wmi_con
        .raw_query(
            "SELECT CurrentTemperature FROM MSAcpi_ThermalZoneTemperature WHERE Active = TRUE",
        )
        .map_err(|e| format!("WMI query: {}", e))?;
    for row in results {
        if let Some(wmi::Variant::UI4(val)) = row.get("CurrentTemperature") {
            return Ok((*val as f32) / 10.0 - 273.15);
        }
    }
    Err("No temp data".into())
}
