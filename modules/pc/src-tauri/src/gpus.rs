//! The graphics cards, as the Task Manager reads them.

use std::ptr::null_mut;

use windows_sys::{
    Wdk::Graphics::Direct3D::{
        D3DKMTCloseAdapter, D3DKMTEnumAdapters2, D3DKMTQueryAdapterInfo, D3DKMT_ADAPTERINFO,
        D3DKMT_ADAPTERREGISTRYINFO, D3DKMT_ADAPTER_PERFDATA, D3DKMT_CLOSEADAPTER,
        D3DKMT_ENUMADAPTERS2, D3DKMT_QUERYADAPTERINFO, KMTQAITYPE_ADAPTERPERFDATA,
        KMTQAITYPE_ADAPTERREGISTRYINFO, KMTQAITYPE_ADAPTERTYPE, KMTQUERYADAPTERINFOTYPE,
    },
    Win32::System::Performance::{
        PdhAddEnglishCounterW, PdhCloseQuery, PdhCollectQueryData, PdhGetFormattedCounterArrayW,
        PdhOpenQueryW, PDH_CSTATUS_NEW_DATA, PDH_CSTATUS_VALID_DATA, PDH_FMT_COUNTERVALUE_ITEM_W,
        PDH_FMT_DOUBLE, PDH_HCOUNTER, PDH_HQUERY, PDH_MORE_DATA,
    },
};

use crate::{
    readings::{graphics_load, Part, Reading},
    words::{text, text_at},
};

// The first bits of D3DKMT_ADAPTERTYPE.
const RENDERS: u32 = 1;
const SOFTWARE: u32 = 1 << 2;
const INDIRECT_DISPLAY: u32 = 1 << 6;

pub struct Gpus {
    query: PDH_HQUERY,
    counter: PDH_HCOUNTER,
}

fn ask<T: Default>(adapter: u32, question: KMTQUERYADAPTERINFOTYPE) -> Option<T> {
    let mut answer = T::default();
    let mut query = D3DKMT_QUERYADAPTERINFO {
        hAdapter: adapter,
        Type: question,
        pPrivateDriverData: (&raw mut answer).cast(),
        PrivateDriverDataSize: size_of::<T>() as u32,
    };
    (unsafe { D3DKMTQueryAdapterInfo(&mut query) } >= 0).then_some(answer)
}

fn adapters() -> Vec<D3DKMT_ADAPTERINFO> {
    let mut list = D3DKMT_ENUMADAPTERS2::default();
    if unsafe { D3DKMTEnumAdapters2(&mut list) } < 0 {
        return Vec::new();
    }
    let mut found = vec![D3DKMT_ADAPTERINFO::default(); list.NumAdapters as usize];
    list.pAdapters = found.as_mut_ptr();
    if unsafe { D3DKMTEnumAdapters2(&mut list) } < 0 {
        return Vec::new();
    }
    found.truncate(list.NumAdapters as usize);
    found
}

fn describe(adapter: &D3DKMT_ADAPTERINFO) -> Option<Reading> {
    let kind: u32 = ask(adapter.hAdapter, KMTQAITYPE_ADAPTERTYPE)?;
    if kind & RENDERS == 0 || kind & (SOFTWARE | INDIRECT_DISPLAY) != 0 {
        return None;
    }
    let names: D3DKMT_ADAPTERREGISTRYINFO = ask(adapter.hAdapter, KMTQAITYPE_ADAPTERREGISTRYINFO)?;
    let state: D3DKMT_ADAPTER_PERFDATA =
        ask(adapter.hAdapter, KMTQAITYPE_ADAPTERPERFDATA).unwrap_or_default();
    // In tenths of a degree. Drivers that do not know leave zero.
    let temperature = state.Temperature as f32 / 10.;
    Some(Reading {
        part: Part::Gpu,
        name: text(&names.AdapterString).trim().into(),
        temperature: (1. ..=130.).contains(&temperature).then_some(temperature),
        rpm: (1..=30_000)
            .contains(&state.FanRPM)
            .then_some(state.FanRPM as f32),
        ..Default::default()
    })
}

impl Gpus {
    pub fn new() -> Self {
        let mut found = Self {
            query: null_mut(),
            counter: null_mut(),
        };
        unsafe {
            if PdhOpenQueryW(std::ptr::null(), 0, &mut found.query) == 0 {
                PdhAddEnglishCounterW(
                    found.query,
                    windows_sys::w!(r"\GPU Engine(*)\Utilization Percentage"),
                    0,
                    &mut found.counter,
                );
                // A percentage needs two readings.
                PdhCollectQueryData(found.query);
            }
        }
        found
    }

    /// How busy each engine of each card is, for each program.
    fn counters(&self) -> Vec<(String, f64)> {
        if self.counter.is_null() || unsafe { PdhCollectQueryData(self.query) } != 0 {
            return Vec::new();
        }
        let (mut size, mut count) = (0, 0);
        let mut read = |buffer: *mut PDH_FMT_COUNTERVALUE_ITEM_W, size: &mut u32| unsafe {
            PdhGetFormattedCounterArrayW(self.counter, PDH_FMT_DOUBLE, size, &mut count, buffer)
        };
        if read(null_mut(), &mut size) != PDH_MORE_DATA {
            return Vec::new();
        }
        // The names are written after the values, in the same buffer.
        let length = size as usize / size_of::<PDH_FMT_COUNTERVALUE_ITEM_W>() + 1;
        let mut buffer = vec![PDH_FMT_COUNTERVALUE_ITEM_W::default(); length];
        if read(buffer.as_mut_ptr(), &mut size) != 0 {
            return Vec::new();
        }
        let known = |status| matches!(status, PDH_CSTATUS_VALID_DATA | PDH_CSTATUS_NEW_DATA);
        let items = buffer.iter().take(count as usize);
        items
            .filter(|item| known(item.FmtValue.CStatus))
            .map(|item| unsafe {
                let name = text_at(item.szName);
                (name, item.FmtValue.Anonymous.doubleValue)
            })
            .collect()
    }

    pub fn read(&mut self) -> Vec<Reading> {
        let counters = self.counters();
        let loads = graphics_load(counters.iter().map(|(name, value)| (&**name, *value)));
        let mut readings = Vec::new();
        for adapter in adapters() {
            if let Some(mut reading) = describe(&adapter) {
                let luid = adapter.AdapterLuid;
                let luid = (u64::from(luid.HighPart as u32) << 32) | u64::from(luid.LowPart);
                reading.id = format!("gpu{}", readings.len());
                // Windows says nothing of an idle card.
                reading.load =
                    (!counters.is_empty()).then(|| loads.get(&luid).copied().unwrap_or_default());
                readings.push(reading);
            }
            let close = D3DKMT_CLOSEADAPTER {
                hAdapter: adapter.hAdapter,
            };
            unsafe { D3DKMTCloseAdapter(&close) };
        }
        readings
    }
}

// Only the thread that reads it uses the query.
unsafe impl Send for Gpus {}

impl Drop for Gpus {
    fn drop(&mut self) {
        if !self.query.is_null() {
            unsafe { PdhCloseQuery(self.query) };
        }
    }
}
