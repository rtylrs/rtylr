import "@typespec/http";
import "@onkt/typespec";

using TypeSpec.Http;

namespace pos.register_slip.v1;

model RecordSlipPrintRequest {
  /** branch_id is the till's location; the entry must have been recorded there. */
  @Onkt.required
  @minValueExclusive(0)
  @encode(string)
  branch_id?: int64;

  /** client_entry_id is the id the till gave the Register entry when it was made. */
  @Onkt.required
  @minLength(8)
  @maxLength(64)
  client_entry_id?: string;

  /** printed_at is when the slip was printed, as RFC 3339; a print sent later from the queue keeps it. */
  @Onkt.required
  @minLength(1)
  @maxLength(40)
  printed_at?: string;

  /** operator_token is the token verify-pin returned to the employee who printed. Sensitive: do not log this field. */
  @maxLength(4096)
  operator_token?: string;
}

model RecordSlipPrintResponse {
  /** recorded is false when the entry's slip was already printed: a reprint writes nothing. */
  recorded: boolean;

  /** entry_id is the server id of the Register entry. */
  @encode(string)
  entry_id: int64;
}
