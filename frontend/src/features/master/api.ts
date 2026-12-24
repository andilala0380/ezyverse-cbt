// API data master (PRD MST-04, 06, 07, 09; Q-110, Q-111): tahun ajaran, kelas, mapel, jenis ujian,
// sesi ujian, dan ruang ujian. Daftar dikembalikan utuh tanpa cursor (Q-138).
import { api } from "@/shared/lib/api-client";
import type { components } from "@/shared/types/api";

type Schemas = components["schemas"];
export type AcademicYear = Schemas["AcademicYearResponse"];
export type SchoolClass = Schemas["ClassResponse"];
export type CodedItem = Schemas["CodedItemResponse"];
export type SlotItem = Schemas["SlotItemResponse"];

export type AcademicYearBody = Schemas["UpdateAcademicYearRequest"];
export type ClassBody = Schemas["UpdateClassRequest"];
export type CodedBody = Schemas["UpdateCodedItemRequest"];
export type SlotBody = Schemas["UpdateSlotItemRequest"];

function need<T>(data: T | undefined): T {
  if (data === undefined) throw new Error("respons kosong");
  return data;
}

const path = (id: string) => ({ params: { path: { id } } });

export const academicYears = {
  list: async () => need((await api.GET("/api/v1/admin/academic-years")).data).items,
  create: async (body: AcademicYearBody) =>
    need(
      (
        await api.POST("/api/v1/admin/academic-years", {
          body: {
            name: body.name ?? "",
            start_date: body.start_date ?? "",
            end_date: body.end_date ?? "",
          },
        })
      ).data,
    ),
  update: async (id: string, body: AcademicYearBody) =>
    need((await api.PATCH("/api/v1/admin/academic-years/{id}", { ...path(id), body })).data),
  remove: async (id: string) => {
    await api.DELETE("/api/v1/admin/academic-years/{id}", path(id));
  },
};

export const classes = {
  list: async () => need((await api.GET("/api/v1/admin/classes")).data).items,
  create: async (body: ClassBody) =>
    need(
      (
        await api.POST("/api/v1/admin/classes", {
          body: { ...body, class_code: body.class_code ?? "" },
        })
      ).data,
    ),
  update: async (id: string, body: ClassBody) =>
    need((await api.PATCH("/api/v1/admin/classes/{id}", { ...path(id), body })).data),
  remove: async (id: string) => {
    await api.DELETE("/api/v1/admin/classes/{id}", path(id));
  },
};

export const subjects = {
  list: async () => need((await api.GET("/api/v1/admin/subjects")).data).items,
  create: async (body: CodedBody) =>
    need(
      (
        await api.POST("/api/v1/admin/subjects", {
          body: { code: body.code ?? "", name: body.name ?? "" },
        })
      ).data,
    ),
  update: async (id: string, body: CodedBody) =>
    need((await api.PATCH("/api/v1/admin/subjects/{id}", { ...path(id), body })).data),
  remove: async (id: string) => {
    await api.DELETE("/api/v1/admin/subjects/{id}", path(id));
  },
};

export const examTypes = {
  list: async () => need((await api.GET("/api/v1/admin/exam-types")).data).items,
  create: async (body: CodedBody) =>
    need(
      (
        await api.POST("/api/v1/admin/exam-types", {
          body: { code: body.code ?? "", name: body.name ?? "" },
        })
      ).data,
    ),
  update: async (id: string, body: CodedBody) =>
    need((await api.PATCH("/api/v1/admin/exam-types/{id}", { ...path(id), body })).data),
  remove: async (id: string) => {
    await api.DELETE("/api/v1/admin/exam-types/{id}", path(id));
  },
};

export const sessionSlots = {
  list: async () => need((await api.GET("/api/v1/admin/session-slots")).data).items,
  create: async (body: SlotBody) =>
    need(
      (
        await api.POST("/api/v1/admin/session-slots", {
          body: { ...body, name: body.name ?? "" },
        })
      ).data,
    ),
  update: async (id: string, body: SlotBody) =>
    need((await api.PATCH("/api/v1/admin/session-slots/{id}", { ...path(id), body })).data),
  remove: async (id: string) => {
    await api.DELETE("/api/v1/admin/session-slots/{id}", path(id));
  },
};

export const rooms = {
  list: async () => need((await api.GET("/api/v1/admin/rooms")).data).items,
  create: async (body: SlotBody) =>
    need(
      (
        await api.POST("/api/v1/admin/rooms", {
          body: { ...body, name: body.name ?? "" },
        })
      ).data,
    ),
  update: async (id: string, body: SlotBody) =>
    need((await api.PATCH("/api/v1/admin/rooms/{id}", { ...path(id), body })).data),
  remove: async (id: string) => {
    await api.DELETE("/api/v1/admin/rooms/{id}", path(id));
  },
};
