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

                // Use sysinfo CPU as primary source
                snap.cpu_usage = sys.global_cpu_usage();

                // Override with WMI CPU if available (same data source as Task Manager)
                if let Some(ref con) = wmi_con {
                    if let Ok(wmi_cpu) = query_cpu_usage(con) {
                        if wmi_cpu > 0.0 {
                            snap.cpu_usage = wmi_cpu;
                        }
                    }
                    snap.cpu_temp = query_cpu_temp(con).unwrap_or(0.0);
                }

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
                thread::sleep(Duration::from_millis(1000));
            }
        });
    }
}

fn init_wmi() -> Result<wmi::WMIConnection, String> {
    let com = wmi::COMLibrary::new().map_err(|e| format!("COM: {}", e))?;
    wmi::WMIConnection::new(com).map_err(|e| format!("WMI: {}", e))
}

fn query_cpu_usage(wmi_con: &wmi::WMIConnection) -> Result<f32, String> {
    use std::collections::HashMap;
    let results: Vec<HashMap<String, wmi::Variant>> = wmi_con
        .raw_query(
            "SELECT PercentProcessorTime FROM Win32_PerfFormattedData_PerfOS_Processor WHERE Name = '_Total'",
        )
        .map_err(|e| format!("WMI CPU: {}", e))?;
    for row in results {
        if let Some(val) = row.get("PercentProcessorTime") {
            if let wmi::Variant::UI8(v) = val {
                return Ok(*v as f32);
            }
            if let wmi::Variant::UI4(v) = val {
                return Ok(*v as f32);
            }
        }
    }
    Err("No CPU data".into())
}

fn query_cpu_temp(wmi_con: &wmi::WMIConnection) -> Result<f32, String> {
    // Try multiple WMI queries in order of reliability
    if let Ok(temp) = try_acpi_thermal_zone(wmi_con) {
        return Ok(temp);
    }
    if let Ok(temp) = try_temperature_probe(wmi_con) {
        return Ok(temp);
    }
    Err("No CPU temp data from any WMI source".into())
}

/// MSAcpi_ThermalZoneTemperature — most common on laptops/OEM desktops
fn try_acpi_thermal_zone(wmi_con: &wmi::WMIConnection) -> Result<f32, String> {
    use std::collections::HashMap;
    let results: Vec<HashMap<String, wmi::Variant>> = wmi_con
        .raw_query("SELECT CurrentTemperature FROM MSAcpi_ThermalZoneTemperature")
        .map_err(|e| format!("ACPI: {}", e))?;
    for row in results {
        if let Some(val) = row.get("CurrentTemperature") {
            let kelvin_tenths = match val {
                wmi::Variant::UI4(v) => *v as f32,
                wmi::Variant::UI8(v) => *v as f32,
                _ => continue,
            };
            // Convert from tenths of Kelvin to Celsius
            let celsius = kelvin_tenths / 10.0 - 273.15;
            // Only return plausible CPU temperature values (0°C to 120°C)
            if celsius > 0.0 && celsius < 120.0 {
                return Ok(celsius);
            }
            // Some systems report in tenths of Celsius directly
            let direct = kelvin_tenths / 10.0;
            if direct > 0.0 && direct < 120.0 {
                return Ok(direct);
            }
        }
    }
    Err("ACPI: no valid temperature found".into())
}

/// Win32_TemperatureProbe — alternative sensor provider
fn try_temperature_probe(wmi_con: &wmi::WMIConnection) -> Result<f32, String> {
    use std::collections::HashMap;
    let results: Vec<HashMap<String, wmi::Variant>> = wmi_con
        .raw_query("SELECT CurrentReading FROM Win32_TemperatureProbe")
        .map_err(|e| format!("Probe: {}", e))?;
    for row in results {
        if let Some(val) = row.get("CurrentReading") {
            let reading = match val {
                wmi::Variant::UI4(v) => *v as f32,
                wmi::Variant::UI8(v) => *v as f32,
                wmi::Variant::R4(v) => *v as f32,
                wmi::Variant::R8(v) => *v as f32,
                _ => continue,
            };
            // Usually in tenths of Celsius
            let celsius = reading / 10.0;
            if celsius > 0.0 && celsius < 120.0 {
                return Ok(celsius);
            }
            if reading > 0.0 && reading < 120.0 {
                return Ok(reading);
            }
        }
    }
    Err("Probe: no valid temperature found".into())
}
