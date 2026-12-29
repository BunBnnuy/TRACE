import crypto from "node:crypto";
import { PocError } from "./constants.mjs";

export function sha256Hex(data) {
  return crypto.createHash("sha256").update(data).digest("hex");
}

export function parseAndValidatePng(bytes) {
  if (!Buffer.isBuffer(bytes) || bytes.length < 24) {
    throw new PocError("invalid_png");
  }
  const signature = Buffer.from([137, 80, 78, 71, 13, 10, 26, 10]);
  if (!bytes.subarray(0, 8).equals(signature)) {
    throw new PocError("invalid_png");
  }
  if (bytes.readUInt32BE(8) !== 13 || bytes.subarray(12, 16).toString("ascii") !== "IHDR") {
    throw new PocError("invalid_png");
  }
  const width = bytes.readUInt32BE(16);
  const height = bytes.readUInt32BE(20);
  if (width < 1 || height < 1 || width > 32768 || height > 32768) {
    throw new PocError("invalid_png");
  }
  return { width, height };
}

export function decodeDataUrl(uri, maxDecodedBytes) {
  if (typeof uri !== "string" || !uri.startsWith("data:")) {
    throw new PocError("unsupported_attachment_uri");
  }
  const comma = uri.indexOf(",");
  if (comma < 0) throw new PocError("invalid_attachment");
  const metadata = uri.slice(5, comma).split(";");
  const mime = (metadata[0] ?? "").trim().toLowerCase();
  if (!metadata.slice(1).some((part) => part.trim().toLowerCase() === "base64")) {
    throw new PocError("invalid_attachment");
  }
  const base64 = uri.slice(comma + 1);
  if (!/^[A-Za-z0-9+/]*={0,2}$/.test(base64) || base64.length % 4 !== 0) {
    throw new PocError("invalid_attachment");
  }
  const bytes = Buffer.from(base64, "base64");
  if (bytes.length > maxDecodedBytes) {
    throw new PocError("attachment_too_large");
  }
  return { mime, bytes, base64 };
}

export function encodePngDataUrl(bytes) {
  return `data:image/png;base64,${Buffer.from(bytes).toString("base64")}`;
}
