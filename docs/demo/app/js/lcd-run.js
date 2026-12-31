import { DEVICE_TEXT, ROUND_TEXT } from './lcd-state.js?v=46188eed';

/** An image element for a data URL, or null when it cannot be read. */
export async function readImage(url) {
  if (!url) return null;
  const image = new Image();
  if (/^https:/.test(url)) image.crossOrigin = 'anonymous'; // else its colours cannot be read back
  image.src = url;
  try {
    await image.decode();
    return image;
  } catch (e) {
    console.error('could not read the picture for the screen:', e);
    return null;
  }
}

export const loadLcdFonts = () => Promise.all([
  document.fonts.load('600 66px Fredoka', '0'),
  document.fonts.load("800 22px 'M PLUS Rounded 1c'", ROUND_TEXT),
  document.fonts.load('500 17px Inter', '0'),
  document.fonts.load("500 17px 'Noto Sans JP'", DEVICE_TEXT),
  document.fonts.load('400 16px DotGothic16', DEVICE_TEXT),
  document.fonts.load('400 16px Misaki', DEVICE_TEXT),
]);
