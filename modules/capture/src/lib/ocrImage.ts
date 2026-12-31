// Give the OCR engine only pixels decoded by WebView2 and encoded again here. A failure to decode or
// draw must stop the recognition.
export async function prepareOcrImage(source: string): Promise<Blob> {
  if (!source.startsWith('data:image/png;base64,iVBORw0KGgo') &&
      !source.startsWith('data:image/jpeg;base64,/9j/')) {
    throw new Error('Unsupported capture format for OCR.');
  }
  const image = new Image();
  image.src = source;
  await image.decode();
  const { naturalWidth: width, naturalHeight: height } = image;
  if (!width || !height) throw new Error('Empty image for OCR.');

  // Keep the proportions, including for tall captures.
  const scale = Math.min(1, 2800 / width, 5600 / height);
  const canvas = document.createElement('canvas');
  canvas.width = Math.max(1, Math.round(width * scale));
  canvas.height = Math.max(1, Math.round(height * scale));
  const context = canvas.getContext('2d');
  if (!context) throw new Error('Image rendering unavailable for OCR.');
  context.imageSmoothingQuality = 'high';
  context.drawImage(image, 0, 0, canvas.width, canvas.height);
  return new Promise<Blob>((resolve, reject) => {
    canvas.toBlob(blob => {
      if (blob?.size && blob.type === 'image/png') resolve(blob);
      else reject(new Error('PNG encoding failed for OCR.'));
    }, 'image/png');
  });
}
