// Bunyi peringatan dua nada (PRD STU-11), sama dengan v1.6. Tanpa berkas suara, sehingga tetap berbunyi
// saat koneksi putus.

const TONE_S = 0.4;
const GAP_S = 0.5;

/** Diam bila browser tidak mendukung atau menahan suara, misalnya sebelum klik pertama siswa. */
export function playChime(repeat = 1): void {
  try {
    const context = new AudioContext();
    let last: OscillatorNode | undefined;
    for (let index = 0; index < repeat; index++) {
      const start = context.currentTime + index * GAP_S;
      const tone = context.createOscillator();
      const volume = context.createGain();
      tone.frequency.setValueAtTime(659.25, start);
      tone.frequency.setValueAtTime(880, start + 0.1);
      volume.gain.setValueAtTime(0.2, start);
      volume.gain.exponentialRampToValueAtTime(0.001, start + TONE_S);
      tone.connect(volume).connect(context.destination);
      tone.start(start);
      tone.stop(start + TONE_S);
      last = tone;
    }
    // Browser membatasi jumlah konteks suara yang terbuka.
    if (last) last.onended = () => void context.close();
  } catch {
    // Tegurannya tetap tampil.
  }
}
