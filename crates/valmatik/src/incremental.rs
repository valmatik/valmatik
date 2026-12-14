// Copyright (c) 2025-2026 Can Matik
// SPDX-License-Identifier: Apache-2.0 OR MIT
//! Reuse a clean validation result only for edits strictly inside one plain XML
//! text region. Invalid edits are transactional. Reindexing always checks XML.
use crate::{DocumentTape, Instant, ValMatikPipeline, ValidationReportV2};
use std::{collections::HashMap, ops::Range};
use valmatik_tape::{
    simd_indexer::{TagBucketIndex, index_xml_into_tape},
    tape::NO_NODE,
};

pub struct XmlSession<'a> {
    pipe: &'a ValMatikPipeline,
    xml: Vec<u8>,
    tape: DocumentTape,
    dependencies: Vec<Vec<Option<Vec<u64>>>>,
    clean: bool,
}
impl<'a> XmlSession<'a> {
    pub fn start(
        pipe: &'a ValMatikPipeline,
        xml: &[u8],
    ) -> Result<(Self, ValidationReportV2), String> {
        let report = pipe.validate_xml_bytes(xml)?;
        let mut tape = DocumentTape::with_capacity(report.node_count);
        index_xml_into_tape(xml, &mut tape).map_err(|e| e.message.to_owned())?;
        let dependencies = pipe
            .layers
            .iter()
            .map(valmatik_rules::analysis::text_dependencies)
            .collect();
        Ok((
            Self {
                pipe,
                xml: xml.to_vec(),
                tape,
                dependencies,
                clean: report.violations.is_empty(),
            },
            report,
        ))
    }
    pub fn xml(&self) -> &[u8] {
        &self.xml
    }
    fn affected(&self, range: &Range<usize>, value: &[u8]) -> Option<Vec<u64>> {
        if !self.clean || value.iter().any(|b| matches!(b, b'<' | b'&')) {
            return None;
        }
        for (i, s) in self.tape.spans.iter().enumerate() {
            let start = s.text_start as usize;
            let end = start + s.text_len as usize;
            if s.first_child == NO_NODE
                && s.text_len > 0
                && start <= range.start
                && range.end <= end
                && !self.xml[start..end]
                    .iter()
                    .any(|b| matches!(b, b'<' | b'&'))
            {
                let mut hashes = vec![];
                let mut j = i as u32;
                while j != NO_NODE {
                    hashes.push(self.tape.local_hashes[j as usize]);
                    j = self.tape.parents[j as usize]
                }
                return Some(hashes);
            }
        }
        None
    }
    /// Returns the new report and the number of patterns evaluated. All schemas
    /// run unconditionally. A previous warning or error forces full reevaluation.
    pub fn edit(
        &mut self,
        range: Range<usize>,
        value: &[u8],
    ) -> Result<(ValidationReportV2, usize), String> {
        let start = Instant::now();
        if self.xml.get(range.clone()).is_none() {
            return Err("Invalid XML byte range".into());
        }
        let affected = self.affected(&range, value);
        let mut xml = Vec::with_capacity(self.xml.len() - range.len() + value.len());
        xml.extend_from_slice(&self.xml[..range.start]);
        xml.extend_from_slice(value);
        xml.extend_from_slice(&self.xml[range.end..]);
        let mut tape = DocumentTape::with_capacity(self.tape.len());
        index_xml_into_tape(&xml, &mut tape)
            .map_err(|e| format!("{} at byte {}", e.message, e.byte_pos))?;
        let mut errors = vec![];
        let mut keys = Vec::new();
        let mut count = 0;
        if !self.pipe.xsd_schemas.is_empty() {
            keys.push(String::from("xsd"))
        }
        for schema in &self.pipe.xsd_schemas {
            errors.extend(schema.validate_document(&xml, &tape))
        }
        let buckets = TagBucketIndex::build(&tape);
        let mut cache = HashMap::new();
        for (layer, deps) in self.pipe.layers.iter().zip(&self.dependencies) {
            if !keys.contains(&layer.layer_key) {
                keys.push(layer.layer_key.clone())
            }
            let mask: Vec<_> = deps
                .iter()
                .map(|d| match (d, &affected) {
                    (Some(tags), Some(changed)) => {
                        changed.iter().any(|h| tags.binary_search(h).is_ok())
                    }
                    _ => true,
                })
                .collect();
            count += mask.iter().filter(|&&x| x).count();
            if mask.contains(&true) {
                layer.evaluate_patterns(
                    &xml,
                    &tape,
                    &buckets,
                    &mut cache,
                    self.pipe.numeric_mode,
                    &mut errors,
                    Some(&mask),
                )
            }
        }
        self.clean = errors.is_empty();
        self.xml = xml;
        self.tape = tape;
        Ok((
            ValidationReportV2::from_violations(
                &self.pipe.ruleset_label,
                &keys,
                errors,
                self.tape.len(),
                start.elapsed().as_secs_f64() * 1e6,
            ),
            count,
        ))
    }
}
