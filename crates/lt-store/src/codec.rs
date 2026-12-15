use std::io::{self, Read, Write};

pub(crate) fn write_u8(w: &mut impl Write, v: u8) -> io::Result<()> {
    w.write_all(&[v])
}

pub(crate) fn write_u32(w: &mut impl Write, v: u32) -> io::Result<()> {
    w.write_all(&v.to_le_bytes())
}

pub(crate) fn write_u64(w: &mut impl Write, v: u64) -> io::Result<()> {
    w.write_all(&v.to_le_bytes())
}

#[allow(dead_code)]
pub(crate) fn write_i128(w: &mut impl Write, v: i128) -> io::Result<()> {
    w.write_all(&v.to_le_bytes())
}

pub(crate) fn write_len(w: &mut impl Write, len: usize) -> io::Result<()> {
    let len_u32 = u32::try_from(len)
        .map_err(|_| io::Error::new(io::ErrorKind::InvalidData, "length exceeds u32::MAX"))?;
    write_u32(w, len_u32)
}

pub(crate) fn write_str(w: &mut impl Write, s: &str) -> io::Result<()> {
    let bytes = s.as_bytes();
    write_len(w, bytes.len())?;
    w.write_all(bytes)
}

pub(crate) fn read_u8(r: &mut impl Read) -> io::Result<u8> {
    let mut buf = [0u8; 1];
    r.read_exact(&mut buf)?;
    Ok(buf[0])
}

pub(crate) fn read_u32(r: &mut impl Read) -> io::Result<u32> {
    let mut buf = [0u8; 4];
    r.read_exact(&mut buf)?;
    Ok(u32::from_le_bytes(buf))
}

pub(crate) fn read_u64(r: &mut impl Read) -> io::Result<u64> {
    let mut buf = [0u8; 8];
    r.read_exact(&mut buf)?;
    Ok(u64::from_le_bytes(buf))
}

pub(crate) fn read_i128(r: &mut impl Read) -> io::Result<i128> {
    let mut buf = [0u8; 16];
    r.read_exact(&mut buf)?;
    Ok(i128::from_le_bytes(buf))
}

pub(crate) fn read_len(r: &mut impl Read) -> io::Result<usize> {
    Ok(read_u32(r)? as usize)
}

pub(crate) fn read_str(r: &mut impl Read) -> io::Result<String> {
    let len = read_len(r)?;
    let mut buf = vec![0u8; len];
    r.read_exact(&mut buf)?;
    String::from_utf8(buf).map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))
}

pub(crate) fn read_header(r: &mut impl Read, expected_magic: &[u8; 4], expected_version: u32) -> io::Result<()> {
    let mut magic = [0u8; 4];
    r.read_exact(&mut magic)?;
    if &magic != expected_magic {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "invalid binary file magic",
        ));
    }
    let version = read_u32(r)?;
    if version != expected_version {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "unsupported binary format version",
        ));
    }
    Ok(())
}
