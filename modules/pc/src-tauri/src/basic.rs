//! What Windows tells any program about this PC: no driver, no administrator rights.

use windows_sys::Win32::{
    Foundation::FILETIME,
    System::{
        Registry::{RegGetValueW, HKEY_LOCAL_MACHINE, RRF_RT_REG_SZ},
        SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX},
        Threading::GetSystemTimes,
    },
};

use crate::{
    drives::Drives,
    gpus::Gpus,
    readings::{Part, Reading},
    words::{text, wide},
};

/// A piece of text of the registry, common to all users.
pub fn registry(key: &str, value: &str) -> Option<String> {
    let mut buffer = [0u16; 256];
    let mut size = size_of_val(&buffer) as u32;
    let status = unsafe {
        RegGetValueW(
            HKEY_LOCAL_MACHINE,
            wide(key).as_ptr(),
            wide(value).as_ptr(),
            RRF_RT_REG_SZ,
            std::ptr::null_mut(),
            buffer.as_mut_ptr().cast(),
            &mut size,
        )
    };
    let text = text(&buffer);
    let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
    (status == 0 && !text.is_empty()).then_some(text)
}

/// The time spent idle and in all, since the PC started.
fn times() -> Option<(u64, u64)> {
    let mut times = [FILETIME::default(); 3];
    let [idle, kernel, user] = &mut times;
    if unsafe { GetSystemTimes(idle, kernel, user) } == 0 {
        return None;
    }
    let [idle, kernel, user] =
        times.map(|t| (u64::from(t.dwHighDateTime) << 32) | u64::from(t.dwLowDateTime));
    // The time of the kernel includes the idle one.
    Some((idle, kernel + user))
}

pub struct Basic {
    cpu: String,
    board: String,
    before: Option<(u64, u64)>,
    gpus: Gpus,
    drives: Drives,
}

impl Basic {
    pub fn new() -> Self {
        let board = r"HARDWARE\DESCRIPTION\System\BIOS";
        Self {
            cpu: registry(
                r"HARDWARE\DESCRIPTION\System\CentralProcessor\0",
                "ProcessorNameString",
            )
            .unwrap_or_default(),
            board: registry(board, "BaseBoardProduct").unwrap_or_default(),
            before: times(),
            gpus: Gpus::new(),
            drives: Drives::watch(),
        }
    }

    fn cpu_load(&mut self) -> Option<f32> {
        let (idle, all) = times()?;
        let (idle_before, all_before) = self.before.replace((idle, all))?;
        let all = all.checked_sub(all_before).filter(|&all| all > 0)?;
        let share = idle.saturating_sub(idle_before) as f32 / all as f32;
        Some((100. - 100. * share).clamp(0., 100.))
    }

    pub fn read(&mut self) -> Vec<Reading> {
        let mut readings = vec![Reading {
            id: "cpu".into(),
            part: Part::Cpu,
            name: self.cpu.clone(),
            load: self.cpu_load(),
            ..Default::default()
        }];
        readings.append(&mut self.gpus.read());
        let mut memory = MEMORYSTATUSEX {
            dwLength: size_of::<MEMORYSTATUSEX>() as u32,
            ..Default::default()
        };
        if unsafe { GlobalMemoryStatusEx(&mut memory) } != 0 {
            readings.push(Reading {
                id: "memory".into(),
                part: Part::Memory,
                load: Some(memory.dwMemoryLoad as f32),
                used: Some(memory.ullTotalPhys - memory.ullAvailPhys),
                total: Some(memory.ullTotalPhys),
                ..Default::default()
            });
        }
        readings.append(&mut self.drives.read());
        if !self.board.is_empty() {
            readings.push(Reading {
                id: "board".into(),
                part: Part::Board,
                name: self.board.clone(),
                ..Default::default()
            });
        }
        readings
    }
}
