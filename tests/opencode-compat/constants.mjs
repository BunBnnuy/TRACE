export const SIMULATED_OPENCODE_VERSION = "2.6.7";
export const LOOPBACK_HOST = "127.0.0.1";
export const OPENCODE_HTTP_MAX_ATTACHMENT_BYTES = 20 * 1024 * 1024;
export const OPENCODE_CLI_RUN_FILE_LIMIT_BYTES = 10 * 1024 * 1024;

export class PocError extends Error {
  constructor(code, detail) {
    super(detail ? `${code}: ${detail}` : code);
    this.name = "PocError";
    this.code = code;
  }
}
