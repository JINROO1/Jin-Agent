//! Lightweight, pure-Rust sandboxed WebAssembly MVP interpreter for Jin Agent extensions.
//!
//! Zero external native dependencies — compiles and runs identically on Linux, macOS,
//! Windows, and Termux (`aarch64-unknown-linux-musl`). Enforces linear memory caps
//! and execution fuel quotas so untrusted extension logic remains bounded.

use std::collections::HashMap;

/// Default execution step limit per WASM invocation.
pub const DEFAULT_WASM_FUEL: u64 = 1_000_000;
/// Maximum linear memory pages (64 KiB each) permitted inside the sandbox (4 MiB).
pub const MAX_WASM_PAGES: usize = 64;
const PAGE_SIZE: usize = 65_536;

/// Value types supported by the embedded WASM MVP runtime.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WasmVal {
    I32(i32),
    I64(i64),
}

impl WasmVal {
    pub fn as_i32(self) -> Result<i32, String> {
        match self {
            WasmVal::I32(v) => Ok(v),
            WasmVal::I64(_) => Err("expected i32 value, got i64".into()),
        }
    }

    pub fn as_i64(self) -> Result<i64, String> {
        match self {
            WasmVal::I64(v) => Ok(v),
            WasmVal::I32(v) => Ok(v as i64),
        }
    }
}

#[derive(Debug, Clone)]
struct FuncType {
    params: Vec<u8>,
    results: Vec<u8>,
}

#[derive(Debug, Clone)]
struct FuncBody {
    locals: Vec<u8>,
    code: Vec<u8>,
}

#[derive(Debug, Clone)]
struct DataSegment {
    offset_expr: Vec<u8>,
    bytes: Vec<u8>,
}

#[derive(Debug, Clone)]
struct GlobalInit {
    val_type: u8,
    mutable: bool,
    init_val: WasmVal,
}

#[derive(Debug, Clone, Copy)]
enum BlockKind {
    Block,
    Loop,
    If,
}

#[derive(Debug, Clone)]
struct ControlFrame {
    kind: BlockKind,
    start_pc: usize,
    end_pc: usize,
    stack_height: usize,
    has_result: bool,
}

/// Parsed WebAssembly module ready for sandboxed instantiation.
#[derive(Debug, Clone)]
pub struct WasmModule {
    types: Vec<FuncType>,
    func_type_indices: Vec<usize>,
    bodies: Vec<FuncBody>,
    initial_pages: usize,
    max_pages: usize,
    globals_init: Vec<GlobalInit>,
    exports: HashMap<String, (u8, u32)>,
    data_segments: Vec<DataSegment>,
}

impl WasmModule {
    /// Parses and validates a WebAssembly binary module (`\0asm\x01\0\0\0`).
    pub fn parse(bytes: &[u8]) -> Result<Self, String> {
        crate::mcp_server::validate_wasm_module_bytes(bytes)?;
        let mut r = Reader::new(&bytes[8..]);
        let mut types = Vec::new();
        let mut func_type_indices = Vec::new();
        let mut bodies = Vec::new();
        let mut initial_pages = 0usize;
        let mut max_pages = MAX_WASM_PAGES;
        let mut globals_init = Vec::new();
        let mut exports = HashMap::new();
        let mut data_segments = Vec::new();

        while !r.is_eof() {
            let section_id = r.u8()?;
            let section_len = r.leb_u32()? as usize;
            let section_bytes = r.slice(section_len)?;
            let mut sr = Reader::new(section_bytes);

            match section_id {
                1 => {
                    let count = sr.leb_u32()? as usize;
                    for _ in 0..count {
                        let tag = sr.u8()?;
                        if tag != 0x60 {
                            return Err(format!("unsupported type form 0x{tag:02x}"));
                        }
                        let pc = sr.leb_u32()? as usize;
                        let params = sr.slice(pc)?.to_vec();
                        let rc = sr.leb_u32()? as usize;
                        let results = sr.slice(rc)?.to_vec();
                        types.push(FuncType { params, results });
                    }
                }
                2 => {
                    let count = sr.leb_u32()? as usize;
                    if count > 0 {
                        return Err(format!(
                            "WASM sandbox rejects {count} unapproved host import(s)"
                        ));
                    }
                }
                3 => {
                    let count = sr.leb_u32()? as usize;
                    for _ in 0..count {
                        func_type_indices.push(sr.leb_u32()? as usize);
                    }
                }
                5 => {
                    let count = sr.leb_u32()? as usize;
                    if count > 0 {
                        let flags = sr.u8()?;
                        let min = sr.leb_u32()? as usize;
                        let max = if flags & 0x01 != 0 {
                            (sr.leb_u32()? as usize).min(MAX_WASM_PAGES)
                        } else {
                            MAX_WASM_PAGES
                        };
                        if min > MAX_WASM_PAGES {
                            return Err(format!(
                                "WASM memory request ({min} pages) exceeds sandbox limit ({MAX_WASM_PAGES})"
                            ));
                        }
                        initial_pages = min;
                        max_pages = max.max(min);
                    }
                }
                6 => {
                    let count = sr.leb_u32()? as usize;
                    for _ in 0..count {
                        let val_type = sr.u8()?;
                        let mutable = sr.u8()? != 0;
                        let init_val = eval_const_expr(&mut sr)?;
                        globals_init.push(GlobalInit {
                            val_type,
                            mutable,
                            init_val,
                        });
                    }
                }
                7 => {
                    let count = sr.leb_u32()? as usize;
                    for _ in 0..count {
                        let name_len = sr.leb_u32()? as usize;
                        let name = String::from_utf8(sr.slice(name_len)?.to_vec())
                            .map_err(|e| format!("invalid export UTF-8: {e}"))?;
                        let kind = sr.u8()?;
                        let idx = sr.leb_u32()?;
                        exports.insert(name, (kind, idx));
                    }
                }
                10 => {
                    let count = sr.leb_u32()? as usize;
                    for _ in 0..count {
                        let body_size = sr.leb_u32()? as usize;
                        let body_slice = sr.slice(body_size)?;
                        let mut br = Reader::new(body_slice);
                        let local_decl_count = br.leb_u32()? as usize;
                        let mut locals = Vec::new();
                        for _ in 0..local_decl_count {
                            let rep = br.leb_u32()? as usize;
                            let ty = br.u8()?;
                            if locals.len() + rep > 4096 {
                                return Err("too many WASM locals".into());
                            }
                            for _ in 0..rep {
                                locals.push(ty);
                            }
                        }
                        let code = br.rest().to_vec();
                        bodies.push(FuncBody { locals, code });
                    }
                }
                11 => {
                    let count = sr.leb_u32()? as usize;
                    for _ in 0..count {
                        let flags = sr.leb_u32()?;
                        if flags != 0 {
                            continue;
                        }
                        let mut expr = Vec::new();
                        loop {
                            let b = sr.u8()?;
                            expr.push(b);
                            if b == 0x0b {
                                break;
                            }
                        }
                        let dlen = sr.leb_u32()? as usize;
                        let dbytes = sr.slice(dlen)?.to_vec();
                        data_segments.push(DataSegment {
                            offset_expr: expr,
                            bytes: dbytes,
                        });
                    }
                }
                _ => {
                    // Custom / table / element / start metadata sections skipped cleanly.
                }
            }
        }

        if func_type_indices.len() != bodies.len() {
            return Err("WASM function section count does not match code section count".into());
        }
        Ok(Self {
            types,
            func_type_indices,
            bodies,
            initial_pages,
            max_pages,
            globals_init,
            exports,
            data_segments,
        })
    }

    /// Returns names of all exported functions in sorted order.
    pub fn exported_functions(&self) -> Vec<String> {
        let mut names: Vec<String> = self
            .exports
            .iter()
            .filter_map(|(name, (kind, _))| if *kind == 0 { Some(name.clone()) } else { None })
            .collect();
        names.sort();
        names
    }
}

/// Live sandboxed instance of a [`WasmModule`].
pub struct WasmInstance {
    module: WasmModule,
    memory: Vec<u8>,
    globals: Vec<(bool, WasmVal)>,
    fuel_limit: u64,
}

impl WasmInstance {
    /// Instantiates `module` with bounded linear memory and `fuel_limit`.
    pub fn new(module: WasmModule, fuel_limit: u64) -> Result<Self, String> {
        let mut memory = vec![0u8; module.initial_pages * PAGE_SIZE];
        for seg in &module.data_segments {
            let mut sr = Reader::new(&seg.offset_expr);
            let offset = eval_const_expr(&mut sr)?.as_i32()? as usize;
            let end = offset
                .checked_add(seg.bytes.len())
                .ok_or_else(|| "WASM data segment overflow".to_string())?;
            if end > memory.len() {
                return Err("WASM data segment out of linear memory bounds".into());
            }
            memory[offset..end].copy_from_slice(&seg.bytes);
        }
        let globals = module
            .globals_init
            .iter()
            .map(|g| {
                let _ = g.val_type;
                (g.mutable, g.init_val)
            })
            .collect();
        Ok(Self {
            module,
            memory,
            globals,
            fuel_limit,
        })
    }

    /// Writes `data` into linear memory starting at `offset`.
    pub fn write_memory(&mut self, offset: usize, data: &[u8]) -> Result<(), String> {
        let end = offset
            .checked_add(data.len())
            .ok_or_else(|| "linear memory write overflow".to_string())?;
        if end > self.memory.len() {
            return Err(format!(
                "linear memory write [{offset}..{end}] exceeds {} bytes",
                self.memory.len()
            ));
        }
        self.memory[offset..end].copy_from_slice(data);
        Ok(())
    }

    /// Reads `len` bytes from linear memory starting at `offset`.
    pub fn read_memory(&self, offset: usize, len: usize) -> Result<&[u8], String> {
        let end = offset
            .checked_add(len)
            .ok_or_else(|| "linear memory read overflow".to_string())?;
        if end > self.memory.len() {
            return Err(format!(
                "linear memory read [{offset}..{end}] exceeds {} bytes",
                self.memory.len()
            ));
        }
        Ok(&self.memory[offset..end])
    }

    /// Calls an exported function by name with scalar arguments.
    pub fn call(&mut self, export_name: &str, args: &[WasmVal]) -> Result<Vec<WasmVal>, String> {
        let Some(&(kind, func_idx)) = self.module.exports.get(export_name) else {
            return Err(format!("WASM export '{export_name}' not found"));
        };
        if kind != 0 {
            return Err(format!("WASM export '{export_name}' is not a function"));
        }
        let mut fuel = self.fuel_limit;
        self.call_func(func_idx as usize, args, &mut fuel, 0)
    }

    /// Executes a Jin extension tool via the WASM JSON ABI:
    /// - Writes `args_json` into linear memory (using exported `alloc(len) -> ptr` if present,
    ///   otherwise offset `0`).
    /// - Invokes `export_name(ptr, len)`.
    /// - If it returns an `i64`, decodes `(out_ptr << 32) | out_len` as UTF-8 text.
    /// - If it returns an `i32`, formats the integer result as text.
    /// - If it takes 0 args, invokes `export_name()` directly.
    pub fn call_tool_json(&mut self, export_name: &str, args_json: &str) -> Result<String, String> {
        let Some(&(kind, func_idx)) = self.module.exports.get(export_name) else {
            return Err(format!("WASM export '{export_name}' not found"));
        };
        if kind != 0 {
            return Err(format!("WASM export '{export_name}' is not a function"));
        }
        let type_idx = *self
            .module
            .func_type_indices
            .get(func_idx as usize)
            .ok_or_else(|| "invalid WASM function index".to_string())?;
        let ftype = self
            .module
            .types
            .get(type_idx)
            .ok_or_else(|| "invalid WASM type index".to_string())?
            .clone();

        let results = if ftype.params.len() == 2 {
            let input = args_json.as_bytes();
            let ptr = if self.module.exports.contains_key("alloc") {
                let res = self.call("alloc", &[WasmVal::I32(input.len() as i32)])?;
                res.first()
                    .copied()
                    .unwrap_or(WasmVal::I32(0))
                    .as_i32()? as usize
            } else {
                0
            };
            self.write_memory(ptr, input)?;
            self.call(
                export_name,
                &[WasmVal::I32(ptr as i32), WasmVal::I32(input.len() as i32)],
            )?
        } else if ftype.params.is_empty() {
            self.call(export_name, &[])?
        } else {
            return Err(format!(
                "WASM tool export '{export_name}' must take () or (i32 ptr, i32 len), got {} params",
                ftype.params.len()
            ));
        };

        match results.first().copied() {
            None => Ok(String::new()),
            Some(WasmVal::I32(v)) => Ok(v.to_string()),
            Some(WasmVal::I64(packed)) => {
                let out_ptr = ((packed as u64) >> 32) as usize;
                let out_len = ((packed as u64) & 0xffff_ffff) as usize;
                let slice = self.read_memory(out_ptr, out_len)?;
                Ok(String::from_utf8_lossy(slice).into_owned())
            }
        }
    }

    fn call_func(
        &mut self,
        func_idx: usize,
        args: &[WasmVal],
        fuel: &mut u64,
        depth: usize,
    ) -> Result<Vec<WasmVal>, String> {
        if depth > 64 {
            return Err("WASM call depth limit exceeded".into());
        }
        let type_idx = *self
            .module
            .func_type_indices
            .get(func_idx)
            .ok_or_else(|| format!("invalid func index {func_idx}"))?;
        let ftype = self
            .module
            .types
            .get(type_idx)
            .ok_or_else(|| format!("invalid type index {type_idx}"))?
            .clone();
        let body = self
            .module
            .bodies
            .get(func_idx)
            .ok_or_else(|| format!("missing body for func {func_idx}"))?
            .clone();
        if args.len() != ftype.params.len() {
            return Err(format!(
                "WASM func expected {} args, got {}",
                ftype.params.len(),
                args.len()
            ));
        }

        let mut locals: Vec<WasmVal> = args.to_vec();
        for ty in &body.locals {
            locals.push(if *ty == 0x7e {
                WasmVal::I64(0)
            } else {
                WasmVal::I32(0)
            });
        }

        let code = &body.code;
        let mut stack: Vec<WasmVal> = Vec::new();
        let mut frames: Vec<ControlFrame> = Vec::new();
        let mut pc = 0usize;

        while pc < code.len() {
            if *fuel == 0 {
                return Err("WASM execution fuel quota exceeded".into());
            }
            *fuel -= 1;

            let op = code[pc];
            pc += 1;
            match op {
                0x00 => return Err("WASM trap: unreachable".into()),
                0x01 => {}
                0x02 | 0x03 => {
                    let kind = if op == 0x02 { BlockKind::Block } else { BlockKind::Loop };
                    let btype = code.get(pc).copied().unwrap_or(0x40);
                    pc += 1;
                    let (_else_pc, end_pc) = scan_matching_end(code, pc)?;
                    frames.push(ControlFrame {
                        kind,
                        start_pc: pc,
                        end_pc,
                        stack_height: stack.len(),
                        has_result: btype != 0x40,
                    });
                }
                0x04 => {
                    let btype = code.get(pc).copied().unwrap_or(0x40);
                    pc += 1;
                    let cond = pop_val(&mut stack)?.as_i32()?;
                    let (else_pc, end_pc) = scan_matching_end(code, pc)?;
                    frames.push(ControlFrame {
                        kind: BlockKind::If,
                        start_pc: pc,
                        end_pc,
                        stack_height: stack.len(),
                        has_result: btype != 0x40,
                    });
                    if cond == 0 {
                        if let Some(ep) = else_pc {
                            pc = ep;
                        } else {
                            let _ = frames.pop();
                            pc = end_pc;
                        }
                    }
                }
                0x05 => {
                    if let Some(frame) = frames.last() {
                        pc = frame.end_pc;
                    }
                }
                0x0b => {
                    if frames.pop().is_none() {
                        break;
                    }
                }
                0x0c => {
                    let depth_arg = read_leb_u32(code, &mut pc)? as usize;
                    if let Some(target_pc) = branch(&mut frames, &mut stack, depth_arg)? {
                        pc = target_pc;
                    } else {
                        break;
                    }
                }
                0x0d => {
                    let depth_arg = read_leb_u32(code, &mut pc)? as usize;
                    let cond = pop_val(&mut stack)?.as_i32()?;
                    if cond != 0 {
                        if let Some(target_pc) = branch(&mut frames, &mut stack, depth_arg)? {
                            pc = target_pc;
                        } else {
                            break;
                        }
                    }
                }
                0x0f => break,
                0x10 => {
                    let callee = read_leb_u32(code, &mut pc)? as usize;
                    let c_type_idx = *self
                        .module
                        .func_type_indices
                        .get(callee)
                        .ok_or_else(|| "invalid call index".to_string())?;
                    let c_type = self.module.types[c_type_idx].clone();
                    let mut c_args = vec![WasmVal::I32(0); c_type.params.len()];
                    for slot in c_args.iter_mut().rev() {
                        *slot = pop_val(&mut stack)?;
                    }
                    let res = self.call_func(callee, &c_args, fuel, depth + 1)?;
                    stack.extend(res);
                }
                0x1a => {
                    let _ = pop_val(&mut stack)?;
                }
                0x1b => {
                    let cond = pop_val(&mut stack)?.as_i32()?;
                    let v2 = pop_val(&mut stack)?;
                    let v1 = pop_val(&mut stack)?;
                    stack.push(if cond != 0 { v1 } else { v2 });
                }
                0x20 => {
                    let idx = read_leb_u32(code, &mut pc)? as usize;
                    stack.push(*locals.get(idx).ok_or_else(|| "invalid local.get".to_string())?);
                }
                0x21 => {
                    let idx = read_leb_u32(code, &mut pc)? as usize;
                    let v = pop_val(&mut stack)?;
                    let slot = locals.get_mut(idx).ok_or_else(|| "invalid local.set".to_string())?;
                    *slot = v;
                }
                0x22 => {
                    let idx = read_leb_u32(code, &mut pc)? as usize;
                    let v = *stack.last().ok_or_else(|| "stack underflow on local.tee".to_string())?;
                    let slot = locals.get_mut(idx).ok_or_else(|| "invalid local.tee".to_string())?;
                    *slot = v;
                }
                0x23 => {
                    let idx = read_leb_u32(code, &mut pc)? as usize;
                    let (_, v) = self.globals.get(idx).ok_or_else(|| "invalid global.get".to_string())?;
                    stack.push(*v);
                }
                0x24 => {
                    let idx = read_leb_u32(code, &mut pc)? as usize;
                    let v = pop_val(&mut stack)?;
                    let (mutable, slot) = self.globals.get_mut(idx).ok_or_else(|| "invalid global.set".to_string())?;
                    if !*mutable {
                        return Err("cannot write immutable WASM global".into());
                    }
                    *slot = v;
                }
                0x28 => {
                    let _align = read_leb_u32(code, &mut pc)?;
                    let offset = read_leb_u32(code, &mut pc)? as usize;
                    let addr = pop_val(&mut stack)?.as_i32()? as usize;
                    let pos = addr.checked_add(offset).ok_or_else(|| "mem overflow".to_string())?;
                    let b = self.read_memory(pos, 4)?;
                    let v = i32::from_le_bytes([b[0], b[1], b[2], b[3]]);
                    stack.push(WasmVal::I32(v));
                }
                0x2c | 0x2d => {
                    let _align = read_leb_u32(code, &mut pc)?;
                    let offset = read_leb_u32(code, &mut pc)? as usize;
                    let addr = pop_val(&mut stack)?.as_i32()? as usize;
                    let pos = addr.checked_add(offset).ok_or_else(|| "mem overflow".to_string())?;
                    let b = self.read_memory(pos, 1)?[0];
                    let v = if op == 0x2c { b as i8 as i32 } else { b as i32 };
                    stack.push(WasmVal::I32(v));
                }
                0x36 => {
                    let _align = read_leb_u32(code, &mut pc)?;
                    let offset = read_leb_u32(code, &mut pc)? as usize;
                    let v = pop_val(&mut stack)?.as_i32()?;
                    let addr = pop_val(&mut stack)?.as_i32()? as usize;
                    let pos = addr.checked_add(offset).ok_or_else(|| "mem overflow".to_string())?;
                    self.write_memory(pos, &v.to_le_bytes())?;
                }
                0x3a => {
                    let _align = read_leb_u32(code, &mut pc)?;
                    let offset = read_leb_u32(code, &mut pc)? as usize;
                    let v = pop_val(&mut stack)?.as_i32()? as u8;
                    let addr = pop_val(&mut stack)?.as_i32()? as usize;
                    let pos = addr.checked_add(offset).ok_or_else(|| "mem overflow".to_string())?;
                    self.write_memory(pos, &[v])?;
                }
                0x3f => {
                    let _ = read_leb_u32(code, &mut pc)?;
                    stack.push(WasmVal::I32((self.memory.len() / PAGE_SIZE) as i32));
                }
                0x40 => {
                    let _ = read_leb_u32(code, &mut pc)?;
                    let delta = pop_val(&mut stack)?.as_i32()? as usize;
                    let cur = self.memory.len() / PAGE_SIZE;
                    if cur + delta > self.module.max_pages {
                        stack.push(WasmVal::I32(-1));
                    } else {
                        self.memory.resize((cur + delta) * PAGE_SIZE, 0);
                        stack.push(WasmVal::I32(cur as i32));
                    }
                }
                0x41 => {
                    let v = read_leb_i32(code, &mut pc)?;
                    stack.push(WasmVal::I32(v));
                }
                0x42 => {
                    let v = read_leb_i64(code, &mut pc)?;
                    stack.push(WasmVal::I64(v));
                }
                0x45 => {
                    let a = pop_val(&mut stack)?.as_i32()?;
                    stack.push(WasmVal::I32(i32::from(a == 0)));
                }
                0x46..=0x4f => {
                    let b = pop_val(&mut stack)?.as_i32()?;
                    let a = pop_val(&mut stack)?.as_i32()?;
                    let r = match op {
                        0x46 => a == b,
                        0x47 => a != b,
                        0x48 => a < b,
                        0x49 => (a as u32) < (b as u32),
                        0x4a => a > b,
                        0x4b => (a as u32) > (b as u32),
                        0x4c => a <= b,
                        0x4d => (a as u32) <= (b as u32),
                        0x4e => a >= b,
                        _ => (a as u32) >= (b as u32),
                    };
                    stack.push(WasmVal::I32(i32::from(r)));
                }
                0x6a..=0x76 => {
                    let b = pop_val(&mut stack)?.as_i32()?;
                    let a = pop_val(&mut stack)?.as_i32()?;
                    let r = match op {
                        0x6a => a.wrapping_add(b),
                        0x6b => a.wrapping_sub(b),
                        0x6c => a.wrapping_mul(b),
                        0x6d => {
                            if b == 0 { return Err("WASM trap: division by zero".into()); }
                            a.wrapping_div(b)
                        }
                        0x6e => {
                            if b == 0 { return Err("WASM trap: division by zero".into()); }
                            ((a as u32).wrapping_div(b as u32)) as i32
                        }
                        0x6f => {
                            if b == 0 { return Err("WASM trap: remainder by zero".into()); }
                            a.wrapping_rem(b)
                        }
                        0x70 => {
                            if b == 0 { return Err("WASM trap: remainder by zero".into()); }
                            ((a as u32).wrapping_rem(b as u32)) as i32
                        }
                        0x71 => a & b,
                        0x72 => a | b,
                        0x73 => a ^ b,
                        0x74 => a.wrapping_shl(b as u32),
                        0x75 => a.wrapping_shr(b as u32),
                        _ => ((a as u32).wrapping_shr(b as u32)) as i32,
                    };
                    stack.push(WasmVal::I32(r));
                }
                0x7c..=0x7e => {
                    let b = pop_val(&mut stack)?.as_i64()?;
                    let a = pop_val(&mut stack)?.as_i64()?;
                    let r = match op {
                        0x7c => a.wrapping_add(b),
                        0x7d => a.wrapping_sub(b),
                        _ => a.wrapping_mul(b),
                    };
                    stack.push(WasmVal::I64(r));
                }
                other => {
                    return Err(format!("unsupported WASM opcode 0x{other:02x}"));
                }
            }
        }

        let mut results = Vec::with_capacity(ftype.results.len());
        for _ in 0..ftype.results.len() {
            results.push(pop_val(&mut stack)?);
        }
        results.reverse();
        Ok(results)
    }
}

fn pop_val(stack: &mut Vec<WasmVal>) -> Result<WasmVal, String> {
    stack.pop().ok_or_else(|| "WASM stack underflow".to_string())
}

fn branch(
    frames: &mut Vec<ControlFrame>,
    stack: &mut Vec<WasmVal>,
    depth: usize,
) -> Result<Option<usize>, String> {
    if depth >= frames.len() {
        return Ok(None);
    }
    let target_idx = frames.len() - 1 - depth;
    let frame = frames[target_idx].clone();
    let keep = if frame.has_result && !matches!(frame.kind, BlockKind::Loop) {
        Some(pop_val(stack)?)
    } else {
        None
    };
    stack.truncate(frame.stack_height);
    if let Some(v) = keep {
        stack.push(v);
    }
    if matches!(frame.kind, BlockKind::Loop) {
        frames.truncate(target_idx + 1);
        Ok(Some(frame.start_pc))
    } else {
        frames.truncate(target_idx);
        Ok(Some(frame.end_pc))
    }
}

fn scan_matching_end(code: &[u8], start_pc: usize) -> Result<(Option<usize>, usize), String> {
    let mut pc = start_pc;
    let mut depth = 1usize;
    let mut else_pc = None;
    while pc < code.len() {
        let op = code[pc];
        pc += 1;
        match op {
            0x02 | 0x03 | 0x04 => {
                depth += 1;
                pc += 1;
            }
            0x05 => {
                if depth == 1 {
                    else_pc = Some(pc);
                }
            }
            0x0b => {
                depth -= 1;
                if depth == 0 {
                    return Ok((else_pc, pc));
                }
            }
            0x0c | 0x0d | 0x10 | 0x20..=0x24 | 0x3f | 0x40 => {
                let _ = read_leb_u32(code, &mut pc)?;
            }
            0x28 | 0x2c | 0x2d | 0x36 | 0x3a => {
                let _ = read_leb_u32(code, &mut pc)?;
                let _ = read_leb_u32(code, &mut pc)?;
            }
            0x41 => {
                let _ = read_leb_i32(code, &mut pc)?;
            }
            0x42 => {
                let _ = read_leb_i64(code, &mut pc)?;
            }
            _ => {}
        }
    }
    Err("unterminated WASM block/loop/if".into())
}

fn eval_const_expr(r: &mut Reader<'_>) -> Result<WasmVal, String> {
    let op = r.u8()?;
    let val = match op {
        0x41 => WasmVal::I32(r.leb_i32()?),
        0x42 => WasmVal::I64(r.leb_i64()?),
        _ => return Err(format!("unsupported const expr opcode 0x{op:02x}")),
    };
    let end = r.u8()?;
    if end != 0x0b {
        return Err("expected end opcode (0x0b) in const expr".into());
    }
    Ok(val)
}

fn read_leb_u32(data: &[u8], pc: &mut usize) -> Result<u32, String> {
    let mut r = Reader { data, pos: *pc };
    let v = r.leb_u32()?;
    *pc = r.pos;
    Ok(v)
}

fn read_leb_i32(data: &[u8], pc: &mut usize) -> Result<i32, String> {
    let mut r = Reader { data, pos: *pc };
    let v = r.leb_i32()?;
    *pc = r.pos;
    Ok(v)
}

fn read_leb_i64(data: &[u8], pc: &mut usize) -> Result<i64, String> {
    let mut r = Reader { data, pos: *pc };
    let v = r.leb_i64()?;
    *pc = r.pos;
    Ok(v)
}

struct Reader<'a> {
    data: &'a [u8],
    pos: usize,
}

impl<'a> Reader<'a> {
    fn new(data: &'a [u8]) -> Self {
        Self { data, pos: 0 }
    }
    fn is_eof(&self) -> bool {
        self.pos >= self.data.len()
    }
    fn rest(&self) -> &'a [u8] {
        &self.data[self.pos..]
    }
    fn u8(&mut self) -> Result<u8, String> {
        let b = *self.data.get(self.pos).ok_or_else(|| "unexpected EOF in WASM".to_string())?;
        self.pos += 1;
        Ok(b)
    }
    fn slice(&mut self, len: usize) -> Result<&'a [u8], String> {
        let end = self.pos.checked_add(len).ok_or_else(|| "WASM length overflow".to_string())?;
        let s = self.data.get(self.pos..end).ok_or_else(|| "unexpected EOF in WASM slice".to_string())?;
        self.pos = end;
        Ok(s)
    }
    fn leb_u32(&mut self) -> Result<u32, String> {
        let mut result = 0u32;
        let mut shift = 0u32;
        loop {
            let b = self.u8()?;
            result |= u32::from(b & 0x7f) << shift;
            if b & 0x80 == 0 {
                return Ok(result);
            }
            shift += 7;
            if shift >= 35 {
                return Err("LEB128 u32 overflow".into());
            }
        }
    }
    fn leb_i32(&mut self) -> Result<i32, String> {
        let mut result = 0i32;
        let mut shift = 0u32;
        let mut b;
        loop {
            b = self.u8()?;
            result |= i32::from(b & 0x7f) << shift;
            shift += 7;
            if b & 0x80 == 0 || shift >= 35 {
                break;
            }
        }
        if shift < 32 && (b & 0x40) != 0 {
            result |= !0i32 << shift;
        }
        Ok(result)
    }
    fn leb_i64(&mut self) -> Result<i64, String> {
        let mut result = 0i64;
        let mut shift = 0u32;
        let mut b;
        loop {
            b = self.u8()?;
            result |= i64::from(b & 0x7f) << shift;
            shift += 7;
            if b & 0x80 == 0 || shift >= 70 {
                break;
            }
        }
        if shift < 64 && (b & 0x40) != 0 {
            result |= !0i64 << shift;
        }
        Ok(result)
    }
}
