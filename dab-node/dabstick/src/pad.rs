//! Programme Associated Data: station text (Dynamic Label) and slideshow images.
//!
//! PAD rides inside each audio access unit (ETSI EN 300 401 section 7.4, TS 102 563
//! section 5.4). Slideshow images arrive as MOT objects (EN 301 234, TS 101 499).

use std::collections::BTreeMap;

use crate::fic::{crc16_ok, decode_label};

const XPAD_LENGTHS: [usize; 8] = [4, 6, 8, 12, 16, 24, 32, 48];

const APP_DGLI: u8 = 1;
const APP_LABEL_START: u8 = 2;
const APP_LABEL_CONT: u8 = 3;
const APP_MOT_START: u8 = 12;
const APP_MOT_CONT: u8 = 13;

const MOT_TYPE_IMAGE: u8 = 2;
const MOT_PARAM_CONTENT_NAME: u8 = 0x0C;

/// Returns (X-PAD in logical order, F-PAD) from the data stream element that leads an
/// access unit. On air the X-PAD bytes are stored reversed.
fn extract_pad(au: &[u8]) -> Option<(Vec<u8>, [u8; 2])> {
    if au.len() < 2 || au[0] >> 5 != 4 {
        return None;
    }
    let (mut length, mut start) = (usize::from(au[1]), 2);
    if length == 255 {
        length += usize::from(*au.get(2)?);
        start = 3;
    }
    let pad = au.get(start..start + length)?;
    let (xpad, fpad) = pad.split_last_chunk::<2>()?;
    Some((xpad.iter().rev().copied().collect(), *fpad))
}

/// Collects label segments; `text` holds the latest complete station text.
#[derive(Default)]
struct DynamicLabel {
    text: Option<String>,
    segment: Vec<u8>,
    collecting: bool,
    toggle: Option<bool>,
    segments: BTreeMap<u8, Vec<u8>>,
    last: Option<u8>,
    charset: u8,
}

impl DynamicLabel {
    /// Feeds an X-PAD data subfield; returns true when the station text changed.
    fn feed(&mut self, start: bool, data: &[u8]) -> bool {
        if start {
            self.segment.clear();
            self.collecting = true;
        } else if !self.collecting {
            return false;
        }
        self.segment.extend_from_slice(data);
        if self.segment.len() < 2 {
            return false;
        }

        let command = self.segment[0] & 0x10 != 0;
        let body = if !command {
            usize::from(self.segment[0] & 0x0F) + 1
        } else if self.segment[0] & 0x0F == 0x02 {
            usize::from(self.segment[1] & 0x0F) + 1 // DL Plus tags carry a body
        } else {
            0
        };
        let total = 2 + body + 2;
        if self.segment.len() < total {
            return false;
        }
        self.collecting = false;
        let segment: Vec<u8> = self.segment.drain(..).take(total).collect();
        if !crc16_ok(&segment) {
            return false;
        }
        if command {
            // 0x01: remove label
            if segment[0] & 0x0F == 0x01 && self.text.as_deref().is_some_and(|t| !t.is_empty()) {
                self.text = Some(String::new());
                return true;
            }
            return false;
        }

        let (toggle, first, last) =
            (segment[0] & 0x80 != 0, segment[0] & 0x40 != 0, segment[0] & 0x20 != 0);
        if self.toggle != Some(toggle) {
            self.toggle = Some(toggle);
            self.segments.clear();
            self.last = None;
        }
        let number = if first {
            self.charset = segment[1] >> 4;
            0
        } else {
            segment[1] >> 4 & 0x07
        };
        self.segments.insert(number, segment[2..total - 2].to_vec());
        if last {
            self.last = Some(number);
        }
        let Some(last) = self.last else {
            return false;
        };
        if (0..=last).any(|i| !self.segments.contains_key(&i)) {
            return false;
        }
        let raw: Vec<u8> = (0..=last)
            .flat_map(|i| self.segments[&i].iter().copied())
            .filter(|&b| b != 0x1F) // preferred word break
            .map(|b| if b == 0x0A || b == 0x0B { b' ' } else { b })
            .collect();
        let text = decode_label(&raw, self.charset).split_whitespace().collect::<Vec<_>>().join(" ");
        let changed = self.text.as_deref() != Some(&text);
        self.text = Some(text);
        changed
    }
}

/// A completed slideshow image.
#[derive(Clone, Debug)]
pub struct Slide {
    pub transport_id: u16,
    /// Content name from the MOT header, often a file name or programme title.
    pub name: String,
    /// "jpg" or "png".
    pub extension: &'static str,
    pub data: Vec<u8>,
}

#[derive(Default)]
struct MotObject {
    header_segments: BTreeMap<u16, Vec<u8>>,
    header_last: Option<u16>,
    body_segments: BTreeMap<u16, Vec<u8>>,
    body_last: Option<u16>,
}

fn join(segments: &BTreeMap<u16, Vec<u8>>, last: Option<u16>) -> Option<Vec<u8>> {
    let last = last?;
    let mut joined = Vec::new();
    for i in 0..=last {
        joined.extend_from_slice(segments.get(&i)?);
    }
    Some(joined)
}

impl MotObject {
    /// Returns a slide once header and body are complete and consistent.
    fn assemble(&self, transport_id: u16) -> Option<Slide> {
        let header = join(&self.header_segments, self.header_last)?;
        let body = join(&self.body_segments, self.body_last)?;
        if header.len() < 7 {
            return None;
        }
        let body_size = usize::from(header[0]) << 20
            | usize::from(header[1]) << 12
            | usize::from(header[2]) << 4
            | usize::from(header[3] >> 4);
        let header_size = usize::from(header[3] & 0x0F) << 9
            | usize::from(header[4]) << 1
            | usize::from(header[5] >> 7);
        let content_type = header[5] >> 1 & 0x3F;
        let content_subtype = u16::from(header[5] & 0x01) << 8 | u16::from(header[6]);
        if body_size != body.len() || content_type != MOT_TYPE_IMAGE {
            return None;
        }
        let extension = match content_subtype {
            1 => "jpg",
            3 => "png",
            _ => return None,
        };

        let mut name = String::new();
        let (mut pos, end) = (7, header_size.min(header.len()));
        while pos < end {
            let (pli, param) = (header[pos] >> 6, header[pos] & 0x3F);
            pos += 1;
            let length = match pli {
                0 => 0,
                1 => 1,
                2 => 4,
                _ => {
                    let mut length = usize::from(*header.get(pos)? & 0x7F);
                    if header[pos] & 0x80 != 0 {
                        pos += 1;
                        length = length << 8 | usize::from(*header.get(pos)?);
                    }
                    pos += 1;
                    length
                }
            };
            let value = header.get(pos..pos + length)?;
            pos += length;
            if param == MOT_PARAM_CONTENT_NAME && !value.is_empty() {
                name = decode_label(&value[1..], value[0] >> 4);
            }
        }
        Some(Slide { transport_id, name, extension, data: body })
    }
}

/// Collects MOT data groups into slideshow images.
#[derive(Default)]
struct Slideshow {
    group: Vec<u8>,
    needed: Option<usize>,
    /// Slideshow sends one object at a time, so only the current one is kept.
    object: Option<(u16, MotObject)>,
    delivered: Option<u16>,
}

impl Slideshow {
    /// Feeds an X-PAD data subfield. `announced` is the data group length from the
    /// length indicator that preceded a start subfield.
    fn feed(&mut self, start: Option<Option<usize>>, data: &[u8]) -> Option<Slide> {
        if let Some(announced) = start {
            self.group.clear();
            self.needed = announced;
        }
        let needed = self.needed?;
        self.group.extend_from_slice(data);
        if self.group.len() < needed {
            return None;
        }
        self.needed = None;
        let group: Vec<u8> = self.group.drain(..).take(needed).collect();
        self.feed_group(&group)
    }

    fn feed_group(&mut self, group: &[u8]) -> Option<Slide> {
        // only CRC protected groups are trusted
        if group.len() < 4 || group[0] & 0x40 == 0 || !crc16_ok(group) {
            return None;
        }
        let (extension, segmented, user_access) =
            (group[0] & 0x80 != 0, group[0] & 0x20 != 0, group[0] & 0x10 != 0);
        let group_type = group[0] & 0x0F;
        if !matches!(group_type, 3 | 4) || !segmented || !user_access {
            return None;
        }
        let payload = &group[..group.len() - 2];
        let mut pos = if extension { 4 } else { 2 };
        let session = payload.get(pos..pos + 5)?;
        let last = session[0] & 0x80 != 0;
        let number = u16::from(session[0] & 0x7F) << 8 | u16::from(session[1]);
        let indicator = usize::from(session[2] & 0x0F);
        if session[2] & 0x10 == 0 || indicator < 2 {
            return None; // no transport id, cannot tell objects apart
        }
        let transport_id = u16::from_be_bytes([session[3], session[4]]);
        pos += 3 + indicator;
        let segment_header = payload.get(pos..pos + 2)?;
        let size = usize::from(segment_header[0] & 0x1F) << 8 | usize::from(segment_header[1]);
        let segment = &payload[pos + 2..];
        if segment.len() != size {
            return None;
        }

        if self.object.as_ref().is_none_or(|(id, _)| *id != transport_id) {
            self.object = Some((transport_id, MotObject::default()));
        }
        let object = &mut self.object.as_mut()?.1;
        if group_type == 3 {
            object.header_segments.insert(number, segment.to_vec());
            if last {
                object.header_last = Some(number);
            }
        } else {
            object.body_segments.insert(number, segment.to_vec());
            if last {
                object.body_last = Some(number);
            }
        }
        if self.delivered == Some(transport_id) {
            return None;
        }
        let slide = object.assemble(transport_id)?;
        self.delivered = Some(transport_id);
        Some(slide)
    }
}

/// What one access unit contributed.
#[derive(Debug, Default)]
pub struct PadEvent {
    /// New station text; an empty string means the station cleared it.
    pub text: Option<String>,
    pub slide: Option<Slide>,
}

/// Feeds on access units; reports station text changes and finished slides.
#[derive(Default)]
pub struct PadDecoder {
    label: DynamicLabel,
    slideshow: Slideshow,
    /// Application type carried over when no contents indicator list is sent.
    continued: Option<u8>,
    group_length: Option<usize>,
}

impl PadDecoder {
    pub fn new() -> Self {
        Self::default()
    }

    /// The latest complete station text, if any arrived yet.
    pub fn text(&self) -> Option<&str> {
        self.label.text.as_deref()
    }

    pub fn feed(&mut self, au: &[u8]) -> PadEvent {
        let mut event = PadEvent::default();
        let previous = self.continued.take();
        let Some((xpad, fpad)) = extract_pad(au) else {
            return event;
        };
        if fpad[0] >> 6 != 0 {
            return event;
        }
        let (indicator, has_ci) = (fpad[0] >> 4 & 0x03, fpad[1] & 0x02 != 0);

        let mut fields: Vec<(u8, usize)> = Vec::new(); // (application type, length)
        let mut offset = 0;
        match (indicator, has_ci) {
            (1, true) => {
                // short X-PAD: one CI byte, three data bytes
                if let Some(&ci) = xpad.first()
                    && ci & 0x1F != 0
                {
                    fields.push((ci & 0x1F, 3));
                }
                offset = 1;
            }
            (2, true) => {
                // variable X-PAD: up to four CI bytes
                for &ci in xpad.iter().take(4) {
                    offset += 1;
                    if ci & 0x1F == 0 {
                        break;
                    }
                    fields.push((ci & 0x1F, XPAD_LENGTHS[usize::from(ci >> 5)]));
                }
            }
            (1 | 2, false) => fields.extend(previous.map(|app| (app, xpad.len()))),
            _ => {}
        }

        let mut label_changed = false;
        for (app, length) in fields {
            let data = &xpad[offset.min(xpad.len())..(offset + length).min(xpad.len())];
            offset += length;
            match app {
                APP_DGLI => {
                    if data.len() >= 4 && crc16_ok(&data[..4]) {
                        self.group_length =
                            Some(usize::from(data[0] & 0x3F) << 8 | usize::from(data[1]));
                    }
                    self.continued = Some(APP_DGLI);
                }
                APP_LABEL_START | APP_LABEL_CONT => {
                    label_changed |= self.label.feed(app == APP_LABEL_START, data);
                    self.continued = Some(APP_LABEL_CONT);
                }
                APP_MOT_START | APP_MOT_CONT => {
                    let start = (app == APP_MOT_START).then(|| self.group_length.take());
                    if let Some(slide) = self.slideshow.feed(start, data) {
                        event.slide = Some(slide);
                    }
                    self.continued = Some(APP_MOT_CONT);
                }
                _ => {}
            }
        }
        if label_changed {
            event.text = self.label.text.clone();
        }
        event
    }
}
