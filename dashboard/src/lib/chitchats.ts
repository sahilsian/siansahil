import type { Order } from "../api";

/**
 * Orders as a Chit Chats import file: the columns of Chit Chats' "Advanced" CSV
 * template, in its order (support.chitchats.com → "How to use the Chit Chats CSV to
 * import shipments"). One line per order. Upload at chitchats.com → Import → CSV.
 */
const COLUMNS = [
  "order_id", "order_store", "name", "address_1", "address_2", "city", "province_code", "postal_code",
  "country_code", "phone", "customer_email", "item_sku", "item_manufacturer_internal_id",
  "item_manufacturer_global_id", "item_description", "item_quantity", "item_unit_value", "value_currency",
  "item_hs_code", "item_hazmat_code", "item_steel_percentage", "item_aluminum_percentage",
  "item_copper_percentage", "item_weight", "item_weight_unit", "item_country_of_origin",
  "item_manufacturer_contact", "item_manufacturer_address_1", "item_manufacturer_address_2",
  "item_manufacturer_city", "item_manufacturer_postal_code", "item_manufacturer_province_code",
  "item_manufacturer_country_code", "item_manufacturer_email", "item_manufacturer_phone", "vat_reference",
  "duties_paid_requested", "package_contents", "package_type", "size_x", "size_y", "size_z", "size_unit",
  "weight", "weight_unit", "postage_type", "signature_requested", "insurance_requested", "ship_date",
  "cheapest_postage_type_requested",
] as const;

type Column = (typeof COLUMNS)[number];

/** The parcel every order goes out in (change per shipment in Chit Chats if one differs). */
export interface PackageDefaults {
  sizeX: string;
  sizeY: string;
  sizeZ: string;
  sizeUnit: "in" | "cm";
  weight: string;
  weightUnit: "lb" | "oz" | "kg" | "g";
}

export const DEFAULT_PACKAGE: PackageDefaults = { sizeX: "", sizeY: "", sizeZ: "", sizeUnit: "in", weight: "", weightUnit: "lb" };

/** Printed pictures (HS 4911.91), made in Canada. */
const HS_CODE = "491191";
const ORIGIN = "CA";

/** Orders collected in person: nothing to post. */
export const isPickup = (order: Order) => /pick\s*-?\s*up/i.test(order.shippingMethod ?? "");

/** Which orders go in the file: not yet shipped, with an address, not picked up. */
export function shippable(orders: Order[]) {
  const open = orders.filter((o) => !o.shippedAt);
  const included = open.filter((o) => o.shippingAddress?.line1 && !isPickup(o));
  return { included, skipped: open.length - included.length };
}

/** A short, readable order number: the first 8 characters of the order's id. */
export const orderNumber = (order: Order) => order.id.replace(/-/g, "").slice(0, 8).toUpperCase();

const cell = (value: string) => (/[",\r\n]/.test(value) || value !== value.trim() ? `"${value.replace(/"/g, '""')}"` : value);

export function chitChatsCsv(orders: Order[], pkg: PackageDefaults): string {
  const lines = [COLUMNS.join(",")];
  for (const order of orders) {
    const a = order.shippingAddress ?? {};
    const quantity = Math.max(1, order.quantity);
    // What the prints themselves cost (shipping taken off), per copy.
    const unitValue = Math.max(0, order.amountTotalCents - order.shippingCents) / quantity / 100;
    const row: Partial<Record<Column, string>> = {
      order_id: orderNumber(order),
      name: a.name || order.customerName || "",
      address_1: a.line1 ?? "",
      address_2: a.line2 ?? "",
      city: a.city ?? "",
      province_code: a.state ?? "",
      postal_code: a.postal_code ?? "",
      country_code: (a.country ?? "").toUpperCase(),
      phone: order.customerPhone ?? "",
      customer_email: order.customerEmail ?? "",
      item_description: `Art print: ${order.printName}`,
      item_quantity: String(quantity),
      item_unit_value: unitValue.toFixed(2),
      value_currency: order.currency.toLowerCase(),
      item_hs_code: HS_CODE,
      item_country_of_origin: ORIGIN,
      package_type: "parcel",
      size_x: pkg.sizeX.trim(),
      size_y: pkg.sizeY.trim(),
      size_z: pkg.sizeZ.trim(),
      size_unit: pkg.sizeUnit,
      weight: pkg.weight.trim(),
      weight_unit: pkg.weightUnit,
    };
    lines.push(COLUMNS.map((c) => cell((row[c] ?? "").replace(/\s+/g, " ").trim())).join(","));
  }
  return lines.join("\r\n") + "\r\n";
}

/** Save the file (with a byte-order mark so Excel reads accents correctly). */
export function downloadCsv(filename: string, csv: string) {
  const url = URL.createObjectURL(new Blob(["﻿", csv], { type: "text/csv;charset=utf-8" }));
  const link = document.createElement("a");
  link.href = url;
  link.download = filename;
  document.body.appendChild(link);
  link.click();
  link.remove();
  setTimeout(() => URL.revokeObjectURL(url), 1000);
}
