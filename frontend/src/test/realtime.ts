// Sambungan realtime tiruan untuk uji komponen: event server disuntikkan lewat soket palsu.
import { act } from "@testing-library/react";

import { wsCodec } from "@/shared/lib/realtime";
import { WsClient } from "@/shared/lib/ws-client";

import { FakeSocket } from "./fake-socket";

export async function openRealtime() {
  const sockets: FakeSocket[] = [];
  let seq = 0;
  const client = new WsClient({
    codec: wsCodec,
    connectUrl: async () => "wss://sekolah.test/ws?ticket=t",
    createSocket: (url) => {
      const socket = new FakeSocket(url);
      sockets.push(socket);
      return socket;
    },
    random: () => 0,
  });
  client.start();
  await Promise.resolve();
  await Promise.resolve();
  const last = () => sockets.at(-1) as FakeSocket;
  last().open();
  return {
    ws: client,
    sockets,
    last,
    /** Event di kanal pribadi siswa. */
    emit: (type: string, data: object) =>
      act(async () => {
        last().receive({ type, topic: "user:siswa", seq: (seq += 1), data });
      }),
  };
}
