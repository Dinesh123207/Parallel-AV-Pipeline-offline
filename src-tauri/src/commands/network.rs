use audit0::commands::button::execute_command;
use audit0::commands::button::scan;
use audit0::utils::constants::{validate_safe_segment, vbox_credentials};
use serde::{Deserialize, Serialize};
use std::env;
use std::fs::{self, File, OpenOptions};
use std::io::{Read, Write};
use std::net::IpAddr;
use std::process::Command;
use std::str;
use tauri::async_runtime::spawn_blocking;
use tauri::{AppHandle, Manager};

#[derive(Serialize, Deserialize, Debug)]
struct NetworkDevice {
    ip: String,
    name: String,
    folders: Vec<String>,
}

fn validate_ip_or_host(ip: &str) -> Result<(), String> {
    if ip.parse::<IpAddr>().is_ok() {
        return Ok(());
    }
    validate_safe_segment(ip, "ip")
}

fn validate_safe_remote_path(path: &str, field: &str) -> Result<(), String> {
    if path.trim().is_empty() {
        return Err(format!("{} cannot be empty", field));
    }
    if path.contains("..") {
        return Err(format!("{} cannot contain path traversal '..'", field));
    }
    let allowed = path
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.' | '/' | '\\' | ':'));
    if !allowed {
        return Err(format!("{} contains disallowed characters", field));
    }
    Ok(())
}

fn network_mapping_path() -> Result<std::path::PathBuf, String> {
    let mut file_path = env::current_dir().map_err(|e| e.to_string())?;
    file_path.pop();
    file_path.push("public");
    file_path.push("network_mapping.json");
    Ok(file_path)
}

fn is_ip_reachable(ip: &str) -> bool {
    if validate_ip_or_host(ip).is_err() {
        return false;
    }
    let output = if cfg!(target_os = "windows") {
        Command::new("ping").args(["-n", "1", ip]).output()
    } else {
        Command::new("ping").args(["-c", "1", ip]).output()
    };
    matches!(output, Ok(o) if o.status.success())
}

#[tauri::command]
pub async fn add_network_device(ip: String, name: String) -> Result<String, String> {
    validate_ip_or_host(&ip)?;
    validate_safe_segment(&name, "name")?;
    let (vbox_user, vbox_password) = vbox_credentials()?;

    if !is_ip_reachable(&ip) {
        return Err("Not able to connect to that device".to_string());
    }

    let file_path = network_mapping_path()?;
    if let Some(parent) = file_path.parent() {
        if !parent.exists() {
            fs::create_dir_all(parent)
                .map_err(|e| format!("Failed to create directory: {}", e))?;
        }
    }

    let new_device = NetworkDevice {
        ip: ip.clone(),
        name: name.clone(),
        folders: vec![],
    };

    let mut devices: Vec<NetworkDevice> = if file_path.exists() {
        let mut contents = String::new();
        File::open(&file_path)
            .map_err(|e| e.to_string())?
            .read_to_string(&mut contents)
            .map_err(|e| e.to_string())?;
        if contents.trim().is_empty() {
            vec![]
        } else {
            serde_json::from_str(&contents).map_err(|e| e.to_string())?
        }
    } else {
        vec![]
    };

    if devices.iter().any(|d| d.ip == ip || d.name == name) {
        return Err("Device with the same IP or name already exists.".to_string());
    }
    devices.push(new_device);

    let updated_data = serde_json::to_string_pretty(&devices).map_err(|e| e.to_string())?;
    File::create(&file_path)
        .and_then(|mut file| file.write_all(updated_data.as_bytes()))
        .map_err(|e| e.to_string())?;

    let vms = ["Win1", "Win2", "Win3"];
    let base_dir_cmds: Vec<String> = vms
        .iter()
        .map(|vm| {
            format!(
                "VBoxManage guestcontrol {} mkdir B:\\networkFolders --username {} --password {}",
                vm, vbox_user, vbox_password
            )
        })
        .collect();
    execute_command(base_dir_cmds).await;

    let device_dir_cmds: Vec<String> = vms
        .iter()
        .map(|vm| {
            format!(
                "VBoxManage guestcontrol {} mkdir B:\\networkFolders\\{} --username {} --password {}",
                vm, name, vbox_user, vbox_password
            )
        })
        .collect();
    execute_command(device_dir_cmds).await;

    Ok("Device added successfully and folder created at VMs".to_string())
}

#[tauri::command]
pub async fn remove_network_device(name: String) -> Result<String, String> {
    validate_safe_segment(&name, "name")?;
    let (vbox_user, vbox_password) = vbox_credentials()?;
    let name_clone = name.clone();

    spawn_blocking(move || {
        let file_path = network_mapping_path()?;
        if !file_path.exists() {
            return Err("Network mapping file does not exist.".to_string());
        }
        let mut contents = String::new();
        File::open(&file_path)
            .map_err(|e| e.to_string())?
            .read_to_string(&mut contents)
            .map_err(|e| e.to_string())?;

        let mut devices: Vec<NetworkDevice> = if contents.trim().is_empty() {
            vec![]
        } else {
            serde_json::from_str(&contents).map_err(|e| e.to_string())?
        };

        let index = devices
            .iter()
            .position(|d| d.name == name)
            .ok_or_else(|| "Device not found.".to_string())?;
        devices.remove(index);

        let updated_data = serde_json::to_string_pretty(&devices).map_err(|e| e.to_string())?;
        File::create(&file_path)
            .and_then(|mut file| file.write_all(updated_data.as_bytes()))
            .map_err(|e| e.to_string())?;
        Ok::<(), String>(())
    })
    .await
    .map_err(|_| "Task panicked".to_string())??;

    // Matches the B:\networkFolders\<name> path created in add_network_device
    let remove_cmds: Vec<String> = ["Win1", "Win2", "Win3"]
        .iter()
        .map(|vm| {
            format!(
                "VBoxManage guestcontrol {} rmdir B:\\networkFolders\\{} --username {} --password {}",
                vm, name_clone, vbox_user, vbox_password
            )
        })
        .collect();
    execute_command(remove_cmds).await;

    Ok(format!("Device {} removed successfully from VMs.", name_clone))
}

#[tauri::command]
pub async fn list_folders(path: String) -> Result<Vec<String>, String> {
    validate_safe_remote_path(&path, "path")?;
    spawn_blocking(move || {
        let output = Command::new("rsync").args(["--list-only", &path]).output();
        match output {
            Ok(output) if output.status.success() => {
                let stdout = str::from_utf8(&output.stdout).map_err(|e| e.to_string())?;
                let folders = stdout
                    .lines()
                    .filter_map(|line| {
                        if line.starts_with('d') {
                            line.split_whitespace().last().map(|s| s.to_string())
                        } else {
                            None
                        }
                    })
                    .collect::<Vec<String>>();
                Ok(folders)
            }
            Ok(output) => Err(format!(
                "Rsync failed: {}",
                String::from_utf8_lossy(&output.stderr)
            )),
            Err(err) => Err(format!("Failed to execute rsync: {}", err)),
        }
    })
    .await
    .map_err(|_| "Task panicked".to_string())?
}

#[tauri::command]
pub async fn select_network_folder(
    ip: String,
    pc_name: String,
    remote_folder_name: String,
    remote_folder_path: String,
) -> Result<String, String> {
    validate_ip_or_host(&ip)?;
    validate_safe_segment(&pc_name, "pc_name")?;
    validate_safe_segment(&remote_folder_name, "remote_folder_name")?;
    validate_safe_remote_path(&remote_folder_path, "remote_folder_path")?;
    let (vbox_user, vbox_password) = vbox_credentials()?;

    let destination_path = format!("/cygdrive/b/networkFolders/{}/{}", pc_name, remote_folder_name);
    let vms = ["Win1", "Win2", "Win3"];

    let create_cmds: Vec<String> = vms
        .iter()
        .map(|vm| {
            format!(
                "VBoxManage guestcontrol {} mkdir {} --username {} --password {}",
                vm, destination_path, vbox_user, vbox_password
            )
        })
        .collect();
    execute_command(create_cmds).await;

    let rsync_cmds: Vec<String> = vms
        .iter()
        .map(|vm| {
            format!(
                "VBoxManage guestcontrol {} run --username {} --password {} --exe cmd.exe -- cmd /c rsync -avh {} {}",
                vm, vbox_user, vbox_password, remote_folder_path, destination_path
            )
        })
        .collect();
    execute_command(rsync_cmds).await;

    add_folder_to_network_mapping(&ip, &pc_name, &destination_path)
        .map_err(|err| format!("Failed to update network_mapping.json: {}", err))?;

    Ok(format!(
        "Folder '{}' from '{}' copied successfully to '{}'.",
        remote_folder_name, ip, destination_path
    ))
}

fn add_folder_to_network_mapping(ip: &str, pc_name: &str, folder_path: &str) -> Result<(), String> {
    let file_path = network_mapping_path()?;
    let mut devices: Vec<NetworkDevice> = if file_path.exists() {
        let mut contents = String::new();
        File::open(&file_path)
            .map_err(|e| e.to_string())?
            .read_to_string(&mut contents)
            .map_err(|e| e.to_string())?;
        if contents.trim().is_empty() {
            vec![]
        } else {
            serde_json::from_str(&contents).map_err(|e| e.to_string())?
        }
    } else {
        vec![]
    };

    let pc_entry = devices
        .iter_mut()
        .find(|entry| entry.ip == ip && entry.name == pc_name)
        .ok_or_else(|| format!("PC entry for IP '{}' and Name '{}' not found.", ip, pc_name))?;

    if !pc_entry.folders.contains(&folder_path.to_string()) {
        pc_entry.folders.push(folder_path.to_string());
    }

    let updated_data = serde_json::to_string_pretty(&devices)
        .map_err(|e| format!("Failed to serialize JSON: {}", e))?;
    OpenOptions::new()
        .write(true)
        .truncate(true)
        .open(&file_path)
        .map_err(|e| e.to_string())?
        .write_all(updated_data.as_bytes())
        .map_err(|e| e.to_string())?;
    Ok(())
}

#[tauri::command]
pub async fn remove_folder(
    ip: String,
    pc_name: String,
    remote_folder_name: String,
) -> Result<String, String> {
    validate_ip_or_host(&ip)?;
    validate_safe_segment(&pc_name, "pc_name")?;
    validate_safe_remote_path(&remote_folder_name, "remote_folder_name")?;
    let (vbox_user, vbox_password) = vbox_credentials()?;

    let remove_cmds: Vec<String> = ["Win1", "Win2", "Win3"]
        .iter()
        .map(|vm| {
            format!(
                "VBoxManage guestcontrol {} rmdir {} --username {} --password {} --recursive",
                vm, remote_folder_name, vbox_user, vbox_password
            )
        })
        .collect();
    execute_command(remove_cmds).await;

    remove_folder_from_network_mapping(&ip, &pc_name, &remote_folder_name)
        .map_err(|err| format!("Failed to update network_mapping.json: {}", err))?;

    Ok(format!(
        "Folder '{}' removed successfully from VMs and network mapping.",
        remote_folder_name
    ))
}

fn remove_folder_from_network_mapping(
    ip: &str,
    pc_name: &str,
    folder_path: &str,
) -> Result<(), String> {
    let file_path = network_mapping_path()?;
    if !file_path.exists() {
        return Err("Network mapping file does not exist.".to_string());
    }
    let mut contents = String::new();
    File::open(&file_path)
        .map_err(|e| e.to_string())?
        .read_to_string(&mut contents)
        .map_err(|e| e.to_string())?;
    let mut devices: Vec<NetworkDevice> = if contents.trim().is_empty() {
        vec![]
    } else {
        serde_json::from_str(&contents).map_err(|e| e.to_string())?
    };

    let pc_entry = devices
        .iter_mut()
        .find(|entry| entry.ip == ip && entry.name == pc_name)
        .ok_or_else(|| format!("PC entry for IP '{}' and Name '{}' not found.", ip, pc_name))?;

    let index = pc_entry
        .folders
        .iter()
        .position(|f| f == folder_path)
        .ok_or_else(|| format!("Folder path '{}' not found for PC '{}'.", folder_path, pc_name))?;
    pc_entry.folders.remove(index);

    let updated_data = serde_json::to_string_pretty(&devices)
        .map_err(|e| format!("Failed to serialize JSON: {}", e))?;
    OpenOptions::new()
        .write(true)
        .truncate(true)
        .open(&file_path)
        .map_err(|e| e.to_string())?
        .write_all(updated_data.as_bytes())
        .map_err(|e| e.to_string())?;
    Ok(())
}

#[tauri::command]
pub async fn scan_network_pc(
    pc_name: String,
    app_handle: AppHandle,
) -> Result<Vec<String>, String> {
    validate_safe_segment(&pc_name, "pc_name")?;
    let (vbox_user, vbox_password) = vbox_credentials()?;

    // Run each engine on its dedicated VM (Win1=Defender, Win3=ESET, Win2=ClamAV)
    let scan_commands = vec![
        format!(
            "VBoxManage guestcontrol Win1 run --username {} --password {} --exe cmd.exe -- cmd /c MpCmdRun.exe -Scan -ScanType 3 -DisableRemediation -File B:\\networkFolders\\{}",
            vbox_user, vbox_password, pc_name
        ),
        format!(
            "VBoxManage guestcontrol Win3 run --username {} --password {} --exe cmd.exe -- cmd /c ecls.exe B:\\networkFolders\\{}",
            vbox_user, vbox_password, pc_name
        ),
        format!(
            "VBoxManage guestcontrol Win2 run --username {} --password {} --exe cmd.exe -- cmd /c clamscan.exe --recursive B:\\networkFolders\\{}",
            vbox_user, vbox_password, pc_name
        ),
    ];

    app_handle
        .emit_all("network_scan_started", serde_json::json!({ "pcName": pc_name }))
        .map_err(|e| format!("Failed to emit event: {}", e))?;

    let scan_result = scan(scan_commands, true).await?;
    let timestamp = scan_result.get(3).cloned().unwrap_or_default();

    app_handle
        .emit_all(
            "network_scan_completed",
            serde_json::json!({ "timestamp": timestamp, "pcName": pc_name }),
        )
        .map_err(|e| format!("Failed to emit event: {}", e))?;

    Ok(scan_result)
}
