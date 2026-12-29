import type { Participant, ParticipantsResponse } from "./api";

/** Siswa yang belum masuk. */
export function sampleParticipant(over: Partial<Participant> = {}): Participant {
  return {
    student_id: "s1",
    participant_id: null,
    name: "Ani Lestari",
    username: "ani",
    nisn: null,
    class_id: "k1",
    class_name: "X-1",
    room_name: "Ruang 1",
    session_slot_name: "Sesi 1",
    status: "terjadwal",
    online: false,
    started_at: null,
    finished_at: null,
    deadline: null,
    answered: 0,
    doubtful: 0,
    question_count: 10,
    strikes: 0,
    focus_indicators: 0,
    ...over,
  };
}

/** `summary` server tidak dipakai layar, sehingga dibiarkan nol. */
export function sampleResponse(
  participants: Participant[],
  over: Partial<ParticipantsResponse> = {},
): ParticipantsResponse {
  return {
    server_now: "2026-12-29T01:00:00Z",
    strike_limit: 5,
    warning_presets: [],
    presence_available: true,
    summary: {
      total: 0,
      terjadwal: 0,
      sudah_login: 0,
      berlangsung: 0,
      diblokir: 0,
      selesai: 0,
    },
    participants,
    ...over,
  };
}
