use super::*;

#[test]
fn reject_changed_archive_and_stop_after_the_first_excess_byte() -> Result<()> {
    use apache_avro::{Schema, Writer};
    use flate2::{Compression, write::GzEncoder};

    let [mut binding, _] = expected()?;
    let mut writer = Writer::new(&Schema::Long, Vec::new())?;
    writer.append_value(42_i64)?;
    let avro = writer.into_inner()?;
    binding.member = "synthetic.avro".into();
    binding.member_size = avro.len();
    binding.member_sha256 = sha256(&avro);
    let mut archive = tar::Builder::new(GzEncoder::new(Vec::new(), Compression::fast()));
    let mut header = tar::Header::new_gnu();
    header.set_size(avro.len() as u64);
    archive.append_data(&mut header, &binding.member, avro.as_slice())?;
    let mut gzip = archive.into_inner()?.finish()?;
    binding.size = gzip.len();
    binding.sha256 = sha256(&gzip);
    assert_eq!(packet(gzip.as_slice(), &binding)?, Value::Long(42));

    let mut oversized = gzip.as_slice().chain(&[1, 2][..]);
    assert!(packet(&mut oversized, &binding).is_err());
    assert_eq!(oversized.into_inner().1, &[2]);

    // Changing gzip MTIME preserves the size and the entire decoded packet.
    gzip[4] ^= 1;
    assert!(packet(gzip.as_slice(), &binding).is_err());
    Ok(())
}

#[test]
fn reject_other_epoch_and_one_unit_changes_to_either_candid() -> Result<()> {
    let [early, late] = expected()?;
    let id = 3_367_316_265_315_015_017;
    let mut row = Candidate {
        candid: id,
        pid: early.pid.parse()?,
        jd: early.jd.parse()?,
        ra: 149.9287041,
        dec: 0.4184451,
        fid: 1,
        programid: 1,
        jdstartref: early.jdstartref,
        jdendref: early.jdendref,
    };
    let object = "ZTF26aaonmha";
    check_identity(object, id, &row, &early)?;
    row.ra = row.ra.next_up();
    assert!(check_identity(object, id, &row, &early).is_err());
    row.ra = 149.9287041;
    row.dec = row.dec.next_up();
    assert!(check_identity(object, id, &row, &early).is_err());
    row.dec = 0.4184451;
    assert!(check_identity("ZTF26aaonmhb", id, &row, &early).is_err());
    assert!(check_identity(object, id, &row, &late).is_err());
    assert!(check_identity(object, id + 1, &row, &early).is_err());
    row.candid += 1;
    assert!(check_identity(object, id, &row, &early).is_err());
    assert!(check_identity(object, id + 1, &row, &early).is_err());
    Ok(())
}
