use super::{Cutout, Product, Result, bounded, sha256};
use flate2::read::GzDecoder;
use serde::Serialize;

const SIDE: usize = 63;
const BLOCK: usize = 2880;
const PLANE: usize = SIDE * SIDE * 4;
const FITS_SIZE: usize = BLOCK + PLANE.div_ceil(BLOCK) * BLOCK;

// One primary header block, no scaling, extensions or alternate layouts in these packets.
const CARDS: [&[u8]; 7] = [
    b"SIMPLE  =  T",
    b"BITPIX  =                  -32",
    b"NAXIS   =                    2",
    b"NAXIS1  =                   63",
    b"NAXIS2  =                   63",
    b"BUNIT   = 'DN      '",
    b"END",
];

#[derive(Serialize)]
pub(super) struct Preview {
    pub(super) file: String,
    sha256: String,
    low: f32,
    high: f32,
    #[serde(skip)]
    pub(super) png: Vec<u8>,
}

pub(super) fn verify(stamp: Cutout<'_>, product: &Product, file: String) -> Result<Preview> {
    if stamp.file_name != product.file || sha256(stamp.stamp_data) != product.gzip_sha256 {
        return Err("wrong cutout name or gzip digest".into());
    }
    let fits = bounded(GzDecoder::new(stamp.stamp_data), FITS_SIZE)?;
    if fits.len() != FITS_SIZE || sha256(&fits) != product.fits_sha256 {
        return Err("wrong FITS size or digest".into());
    }
    let (header, _) = fits[..BLOCK].as_chunks::<80>();
    if !header
        .iter()
        .take(CARDS.len())
        .map(|card| card.trim_ascii_end())
        .eq(CARDS)
    {
        return Err("unexpected FITS primary image".into());
    }
    let plane = &fits[BLOCK..BLOCK + PLANE];
    if sha256(plane) != product.pixels_sha256 {
        return Err("wrong native pixel digest".into());
    }
    let samples = || {
        plane
            .as_chunks::<4>()
            .0
            .iter()
            .map(|&word| f32::from_be_bytes(word))
    };
    let mask: Vec<_> = samples().map(|v| u8::from(!v.is_finite())).collect();
    let mut finite: Vec<_> = samples().filter(|v| v.is_finite()).collect();
    if sha256(&mask) != product.invalid_mask || mask.len() - finite.len() != product.invalid {
        return Err("wrong invalid pixel mask".into());
    }
    finite.sort_unstable_by(f32::total_cmp);
    let last = finite.len().checked_sub(1).ok_or("no finite samples")?;
    let (low, high) = (finite[last / 100], finite[99 * last / 100]);
    if low >= high {
        return Err("empty stretch range".into());
    }
    let mut pixels = Vec::with_capacity(SIDE * SIDE * 2);
    for value in samples() {
        if value.is_finite() {
            let grey = (value - low) / (high - low) * 255.0;
            pixels.extend([grey.clamp(0.0, 255.0).round() as u8, 255]);
        } else {
            pixels.extend([0, 0]);
        }
    }
    let mut png = Vec::new();
    let mut encoder = png::Encoder::new(&mut png, SIDE as u32, SIDE as u32);
    encoder.set_color(png::ColorType::GrayscaleAlpha);
    encoder.set_depth(png::BitDepth::Eight);
    let mut writer = encoder.write_header()?;
    writer.write_image_data(&pixels)?;
    writer.finish()?;
    Ok(Preview {
        file,
        sha256: sha256(&png),
        low,
        high,
        png,
    })
}

#[test]
fn synthetic_preview_preserves_the_native_rows_and_invalid_mask() -> Result<()> {
    use flate2::{Compression, write::GzEncoder};
    use std::io::{Cursor, Write};

    let mut fits = vec![0; FITS_SIZE];
    fits[..BLOCK].fill(b' ');
    for (card, content) in fits.chunks_mut(80).zip(CARDS) {
        card[..content.len()].copy_from_slice(content);
    }
    let plane = &mut fits[BLOCK..BLOCK + PLANE];
    for (index, word) in plane.as_chunks_mut::<4>().0.iter_mut().enumerate() {
        let value = match index {
            2 => f32::NAN,
            SIDE => f32::INFINITY,
            _ => index as f32,
        };
        *word = value.to_be_bytes();
    }
    let mut mask = [0; SIDE * SIDE];
    mask[2] = 1;
    mask[SIDE] = 1;
    let pixels_sha256 = sha256(plane);
    let mut gzip = GzEncoder::new(Vec::new(), Compression::fast());
    gzip.write_all(&fits)?;
    let bytes = gzip.finish()?;
    let mut product = Product {
        file: "science.fits.gz".into(),
        gzip_sha256: sha256(&bytes),
        fits_sha256: sha256(&fits),
        pixels_sha256,
        invalid: 2,
        invalid_mask: sha256(&mask),
    };
    let preview = |name, expected: &Product| {
        verify(
            Cutout {
                file_name: name,
                stamp_data: &bytes,
            },
            expected,
            "synthetic.png".into(),
        )
    };
    assert!(preview("difference.fits.gz", &product).is_err());
    let valid = preview("science.fits.gz", &product)?;
    let mut reader = png::Decoder::new(Cursor::new(valid.png)).read_info()?;
    let mut pixels = [0; SIDE * SIDE * 2];
    let frame = reader.next_frame(&mut pixels)?;
    assert_eq!((frame.width, frame.height), (63, 63));
    assert_eq!(&pixels[..6], &[0, 255, 0, 255, 0, 0]);
    assert_eq!(&pixels[SIDE * 2..SIDE * 2 + 2], &[0, 0]);
    assert_eq!(pixels.last_chunk::<2>(), Some(&[255, 255]));
    mask.swap(0, 2);
    product.invalid_mask = sha256(&mask);
    assert!(preview("science.fits.gz", &product).is_err());
    Ok(())
}
