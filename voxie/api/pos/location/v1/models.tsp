import "@typespec/http";
import "@onkt/typespec";

using TypeSpec.Http;

namespace pos.location.v1;

/** Location is a physical POS location for a business. */
model Location {
  @encode(string)
  id: int64;

  /** owner_id identifies the tenant that owns the resource. */
  @encode(string)
  owner_id: int64;

  name: string;
  address: string;
  phone: string;
  is_active: boolean;

  /** warehouse_id is the warehouse chosen for this location's stock; 0 means automatic. */
  @encode(string)
  warehouse_id: int64;

  /**
   * stock_warehouse_id is the warehouse POS sales here take stock from now. 0 means none:
   * they use a stock location of their own, outside every warehouse.
   */
  @encode(string)
  stock_warehouse_id: int64;

  /** created_at is when the record was created. */
  created_at: string;

  /** updated_at is when the record was last updated. */
  updated_at: string;
}

model CreateLocationRequest {
  @Onkt.required
  name: string;

  address: string;
  phone: string;

  /** Defaults to true when absent. */
  is_active?: boolean;

  /** The warehouse POS sales here take stock from. Absent or 0 means automatic. */
  @encode(string)
  warehouse_id?: int64;
}

model CreateLocationResponse {
  @encode(string)
  location_id: int64;

  message: string;
}

model ListLocationsRequest {}

model ListLocationsResponse {
  locations: Location[];
}

model UpdateLocationBody {
  @Onkt.required
  name: string;

  address: string;
  phone: string;

  /** Unchanged when absent. */
  is_active?: boolean;

  /** The warehouse POS sales here take stock from. Unchanged when absent; 0 means automatic. */
  @encode(string)
  warehouse_id?: int64;
}

model UpdateLocationRequest {
  /** id is the unique identifier for the location. */
  @minValueExclusive(0)
  @encode(string)
  id: int64;

  /** body carries updatable location fields bound from the HTTP payload. */
  @body
  body: UpdateLocationBody;
}

model UpdateLocationResponse {
  message: string;
}
