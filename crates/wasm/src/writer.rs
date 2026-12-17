//! Writer sessions share the loaded base and the batch decoder.
use super::*;
use inkcommons_recognizer::WriterAdapter;

thread_local! {
    static WRITERS: RefCell<Sessions<WriterAdapter<'static>>> = const { RefCell::new(Sessions::new()) };
}

#[no_mangle]
pub extern "C" fn writer_create(seed: u32) -> u32 {
    reply(WRITERS.with_borrow_mut(|writers| {
        if writers.open.len() >= 4 {
            return Err("writer session limit reached".into());
        }
        let id = writers.insert(WriterAdapter::new(&engine()?.model, seed)?)?;
        Ok(id.to_string().into_bytes())
    }))
}

fn with_writer(id: u32, f: impl FnOnce(&mut WriterAdapter) -> Result<Vec<u8>, String>) -> u32 {
    reply(WRITERS.with_borrow_mut(|writers| {
        let index = writers.index(id)?;
        f(&mut writers.open[index].1)
    }))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Confirmed {
    ink: Input,
    text: String,
}

#[no_mangle]
pub extern "C" fn writer_add(id: u32) -> u32 {
    with_writer(id, |writer| {
        if BUFFER.with_borrow(Vec::len) > 512 * 1024 {
            return Err("writer request too large".into());
        }
        let sample: Confirmed = read_request()?;
        writer.add_confirmed(&sample.ink.ink()?, &sample.text)?;
        Ok(Vec::new())
    })
}

#[no_mangle]
pub extern "C" fn writer_update(id: u32) -> u32 {
    with_writer(id, |writer| {
        serde_json::to_vec(&writer.update()?).map_err(|e| e.to_string())
    })
}

#[no_mangle]
pub extern "C" fn writer_recognize(id: u32) -> u32 {
    with_writer(id, |writer| engine()?.recognize(writer.reader()))
}

#[no_mangle]
pub extern "C" fn writer_undo(id: u32) -> u32 {
    with_writer(id, |writer| Ok(writer.undo().to_string().into_bytes()))
}

#[no_mangle]
pub extern "C" fn writer_base_hash(id: u32) -> u32 {
    with_writer(id, |writer| Ok(writer.base_hash().to_vec()))
}

#[no_mangle]
pub extern "C" fn writer_export(id: u32) -> u32 {
    with_writer(id, |writer| Ok(writer.export_bytes()))
}

// Invalidate outstanding handles only after successful replacement.
fn replace(id: u32, bytes: Option<Vec<u8>>) -> u32 {
    reply(WRITERS.with_borrow_mut(|writers| {
        let index = writers.index(id)?;
        let next = writers.next_id()?;
        let (key, writer) = &mut writers.open[index];
        match bytes {
            Some(data) => writer.import_bytes(&data)?,
            None => writer.reset(),
        }
        *key = next;
        Ok(next.to_string().into_bytes())
    }))
}

#[no_mangle]
pub extern "C" fn writer_reset(id: u32) -> u32 {
    replace(id, None)
}

#[no_mangle]
pub extern "C" fn writer_import(id: u32) -> u32 {
    replace(id, Some(BUFFER.take()))
}

#[no_mangle]
pub extern "C" fn writer_dispose(id: u32) -> u32 {
    reply(WRITERS.with_borrow_mut(|writers| {
        writers.take(id)?;
        Ok(Vec::new())
    }))
}
