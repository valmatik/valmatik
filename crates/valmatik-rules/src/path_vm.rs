// Copyright (c) 2025-2026 Can Matik
// SPDX-License-Identifier: Apache-2.0 OR MIT
//! Compile pure child paths into reverse parent tests. Other contexts keep their
//! full XPath evaluator. Only selection is shared, never rule claim state.
use crate::vm_expr::{Axis, ItemNode, NameTest, VmExpr};
use std::collections::HashMap;
use valmatik_tape::tape::{DocumentTape, NO_NODE};

#[repr(C, align(16))]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
struct Step {
    local: u64,
    ns: u64,
}
const _: () = assert!(std::mem::size_of::<Step>() == 16);
#[derive(Debug, Clone, Default)]
pub(crate) struct PathVm {
    code: Vec<Step>,
    paths: Vec<(std::ops::Range<usize>, bool)>,
    by_leaf: HashMap<u64, Vec<usize>>,
}
#[derive(Default)]
pub(crate) struct Matches {
    heads: Vec<usize>,
    arena: Vec<(u32, usize)>,
}
impl Matches {
    pub fn append(&self, slot: usize, out: &mut Vec<ItemNode>) {
        let mut i = self.heads[slot];
        while i != usize::MAX {
            let (node, next) = self.arena[i];
            out.push(ItemNode::Elem(node));
            i = next
        }
    }
}
impl PathVm {
    pub fn intern(&mut self, expr: &VmExpr) -> Option<usize> {
        let start = self.code.len();
        let mut cur = expr;
        let absolute = loop {
            match cur {
                VmExpr::Root => break true,
                VmExpr::MapSlash { left, right } => match &**right {
                    VmExpr::AxisStep {
                        axis: Axis::DescendantOrSelf,
                        test: NameTest::Node,
                    } if matches!(**left, VmExpr::Root) => break false,
                    VmExpr::AxisStep {
                        axis: Axis::Child,
                        test,
                    } => {
                        let step = match test {
                            NameTest::QName(ns, local, _) => Step {
                                local: *local,
                                ns: ns.unwrap_or(0),
                            },
                            NameTest::LocalOnly(local, _) => Step {
                                local: *local,
                                ns: 0,
                            },
                            _ => {
                                self.code.truncate(start);
                                return None;
                            }
                        };
                        self.code.push(step);
                        cur = left;
                    }
                    _ => {
                        self.code.truncate(start);
                        return None;
                    }
                },
                _ => {
                    self.code.truncate(start);
                    return None;
                }
            }
        };
        let leaf = self.code.get(start)?.local;
        let slots = self.by_leaf.entry(leaf).or_default();
        for &slot in slots.iter() {
            let (range, abs) = &self.paths[slot];
            if *abs == absolute && self.code[range.clone()] == self.code[start..] {
                self.code.truncate(start);
                return Some(slot);
            }
        }
        let slot = self.paths.len();
        slots.push(slot);
        self.paths.push((start..self.code.len(), absolute));
        Some(slot)
    }
    pub fn run(&self, tape: &DocumentTape) -> Matches {
        if self.paths.is_empty() {
            return Matches::default();
        }
        let mut hits = Matches {
            heads: vec![usize::MAX; self.paths.len()],
            arena: Vec::new(),
        };
        // Reverse traversal and head insertion give document order without a sort.
        for (i, lh) in tape.local_hashes.iter().enumerate().rev() {
            let Some(slots) = self.by_leaf.get(lh) else {
                continue;
            };
            'slot: for &slot in slots {
                let (range, absolute) = &self.paths[slot];
                let mut idx = i as u32;
                for step in &self.code[range.clone()] {
                    if idx == NO_NODE {
                        continue 'slot;
                    }
                    let j = idx as usize;
                    let ns = tape.ns_hashes[j];
                    if tape.local_hashes[j] != step.local
                        || (step.ns != 0 && ns != 0 && ns != step.ns)
                    {
                        continue 'slot;
                    }
                    idx = tape.parents[j];
                }
                if *absolute && idx != NO_NODE {
                    continue;
                }
                hits.arena.push((i as u32, hits.heads[slot]));
                hits.heads[slot] = hits.arena.len() - 1;
            }
        }
        hits
    }
}
