//! DAB Fast Information Channel parser (ETSI EN 300 401): FIBs in, station list out.

use std::collections::BTreeMap;

/// EBU Latin based repertoire (ETSI TS 101 756 annex C), codes 0x80..0xFF.
const EBU_LATIN_HIGH: &str = "áàéèíìóòúùÑÇŞß¡Ĳ\
    âäêëîïôöûüñçşğıĳ\
    ªα©‰Ğěňőπ€£$←↑→↓\
    º¹²³±İńűµ¿÷°¼½¾§\
    ÁÀÉÈÍÌÓÒÚÙŘČŠŽÐĿ\
    ÂÄÊËÎÏÔÖÛÜřčšžđŀ\
    ÃÅÆŒŷÝÕØÞŊŔĆŚŹŦð\
    ãåæœŵýõøþŋŕćśźŧÿ";

/// Capacity units per 8 kbit/s (EEP-A) and per 32 kbit/s (EEP-B), by protection level.
const EEP_A_CU: [u16; 4] = [12, 8, 6, 4];
const EEP_B_CU: [u16; 4] = [27, 21, 18, 15];

/// Audio service component type of DAB+.
pub const ASCTY_DAB_PLUS: u8 = 63;

/// CRC-16-CCITT (initial value 0xFFFF, inverted) over all but the last two bytes.
pub fn crc16_ok(data: &[u8]) -> bool {
    let Some((body, check)) = data.split_last_chunk::<2>() else {
        return false;
    };
    let mut crc = 0xFFFFu16;
    for &byte in body {
        crc ^= u16::from(byte) << 8;
        for _ in 0..8 {
            crc = if crc & 0x8000 != 0 { crc << 1 ^ 0x1021 } else { crc << 1 };
        }
    }
    !crc == u16::from_be_bytes(*check)
}

/// Decodes a label in one of the DAB character sets, trimming padding.
pub fn decode_label(raw: &[u8], charset: u8) -> String {
    let text: String = match charset {
        0x0F => String::from_utf8_lossy(raw).into_owned(),
        0x06 => {
            let units: Vec<u16> =
                raw.chunks_exact(2).map(|pair| u16::from_be_bytes([pair[0], pair[1]])).collect();
            String::from_utf16_lossy(&units)
        }
        _ => raw
            .iter()
            .map(|&b| match b {
                0x80.. => EBU_LATIN_HIGH.chars().nth(usize::from(b - 0x80)).unwrap_or('?'),
                _ => char::from(b),
            })
            .collect(),
    };
    text.trim_matches(['\0', ' ']).to_string()
}

#[derive(Clone, Debug)]
pub struct SubChannel {
    pub start: u16,
    pub size: u16,
    /// kbit/s; 0 for classic DAB sub-channels, which are not supported.
    pub bitrate: u16,
    pub protection: String,
}

#[derive(Clone, Debug)]
pub struct Component {
    pub subch_id: u8,
    pub audio: bool,
    /// ASCTy for audio, DSCTy for data.
    pub type_code: u8,
    pub primary: bool,
}

#[derive(Clone, Debug, Default)]
pub struct Service {
    pub sid: u32,
    pub label: String,
    /// Stream mode components only.
    pub components: Vec<Component>,
    /// FIG 0/2 seen; packet mode services keep no components.
    described: bool,
}

impl Service {
    pub fn primary_audio(&self) -> Option<&Component> {
        self.components.iter().find(|c| c.audio && c.primary)
    }
}

#[derive(Clone, Debug, Default)]
pub struct Ensemble {
    pub eid: Option<u16>,
    pub label: String,
    pub subchannels: BTreeMap<u8, SubChannel>,
    pub services: BTreeMap<u32, Service>,
}

impl Ensemble {
    /// Parses one FIB; returns false if its CRC is bad.
    pub fn feed(&mut self, fib: &[u8; 32]) -> bool {
        if !crc16_ok(fib) {
            return false;
        }
        let mut pos = 0;
        while pos < 30 && fib[pos] != 0xFF {
            let (fig_type, length) = (fib[pos] >> 5, usize::from(fib[pos] & 0x1F));
            if length == 0 || pos + 1 + length > 30 {
                break;
            }
            let body = &fib[pos + 1..pos + 1 + length];
            match fig_type {
                0 => self.fig0(body),
                1 => self.fig1(body),
                _ => {}
            }
            pos += 1 + length;
        }
        true
    }

    /// True once every service has a label and every audio sub-channel is described.
    pub fn complete(&self) -> bool {
        !self.label.is_empty()
            && !self.services.is_empty()
            && self.services.values().all(|service| {
                !service.label.is_empty()
                    && service.described
                    && service.components.iter().all(|c| self.subchannels.contains_key(&c.subch_id))
            })
    }

    /// Services that carry DAB+ audio, sorted by label.
    pub fn stations(&self) -> Vec<&Service> {
        let mut stations: Vec<&Service> = self
            .services
            .values()
            .filter(|s| s.primary_audio().is_some_and(|c| c.type_code == ASCTY_DAB_PLUS))
            .collect();
        stations.sort_by_key(|s| s.label.to_lowercase());
        stations
    }

    fn service(&mut self, sid: u32) -> &mut Service {
        self.services.entry(sid).or_insert_with(|| Service { sid, ..Default::default() })
    }

    fn fig0(&mut self, body: &[u8]) {
        let (next_config, other_ensemble, long_sid) =
            (body[0] & 0x80 != 0, body[0] & 0x40 != 0, body[0] & 0x20 != 0);
        let (extension, data) = (body[0] & 0x1F, &body[1..]);
        if next_config || other_ensemble {
            return;
        }
        match extension {
            0 if data.len() >= 2 => self.eid = Some(u16::from_be_bytes([data[0], data[1]])),
            1 => self.fig0_1(data),
            2 => self.fig0_2(data, if long_sid { 4 } else { 2 }),
            _ => {}
        }
    }

    fn fig0_1(&mut self, data: &[u8]) {
        let mut pos = 0;
        while pos + 3 <= data.len() {
            let subch_id = data[pos] >> 2;
            let start = u16::from(data[pos] & 0x03) << 8 | u16::from(data[pos + 1]);
            let subchannel = if data[pos + 2] & 0x80 != 0 {
                // long form, equal error protection
                if pos + 4 > data.len() {
                    break;
                }
                let (option, level) = (data[pos + 2] >> 4 & 0x07, usize::from(data[pos + 2] >> 2 & 0x03));
                let size = u16::from(data[pos + 2] & 0x03) << 8 | u16::from(data[pos + 3]);
                pos += 4;
                let (bitrate, protection) = if option == 0 {
                    (size / EEP_A_CU[level] * 8, format!("EEP {}-A", level + 1))
                } else {
                    (size / EEP_B_CU[level] * 32, format!("EEP {}-B", level + 1))
                };
                SubChannel { start, size, bitrate, protection }
            } else {
                // short form: classic DAB with unequal error protection
                pos += 3;
                SubChannel { start, size: 0, bitrate: 0, protection: "UEP".to_string() }
            };
            self.subchannels.insert(subch_id, subchannel);
        }
    }

    fn fig0_2(&mut self, data: &[u8], sid_len: usize) {
        let mut pos = 0;
        while pos + sid_len + 1 <= data.len() {
            let sid = data[pos..pos + sid_len].iter().fold(0u32, |acc, &b| acc << 8 | u32::from(b));
            let count = usize::from(data[pos + sid_len] & 0x0F);
            pos += sid_len + 1;
            if pos + 2 * count > data.len() {
                break;
            }
            let components = data[pos..pos + 2 * count]
                .chunks_exact(2)
                .filter(|pair| pair[0] >> 6 <= 1) // MSC stream audio / data; packet mode has no sub-channel here
                .map(|pair| Component {
                    subch_id: pair[1] >> 2,
                    audio: pair[0] >> 6 == 0,
                    type_code: pair[0] & 0x3F,
                    primary: pair[1] & 0x02 != 0,
                })
                .collect();
            let service = self.service(sid);
            service.components = components;
            service.described = true;
            pos += 2 * count;
        }
    }

    fn fig1(&mut self, body: &[u8]) {
        let (charset, other_ensemble, extension) = (body[0] >> 4, body[0] & 0x08 != 0, body[0] & 0x07);
        if other_ensemble {
            return;
        }
        let id_len = match extension {
            0 | 1 => 2,
            5 => 4,
            _ => return,
        };
        if body.len() < 1 + id_len + 16 {
            return;
        }
        let id = body[1..1 + id_len].iter().fold(0u32, |acc, &b| acc << 8 | u32::from(b));
        let label = decode_label(&body[1 + id_len..1 + id_len + 16], charset);
        if extension == 0 {
            self.eid = Some(id as u16);
            self.label = label;
        } else {
            self.service(id).label = label;
        }
    }
}
