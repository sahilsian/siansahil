// Client for the server's dashboard API (same origin, cookie session).
// Every request carries X-Dashboard-Request: the server refuses state-changing
// requests without it, which blocks cross-site forms and scripts.

export class ApiError extends Error {
  status: number;
  code: string;
  constructor(status: number, code: string, message: string) {
    super(message);
    this.status = status;
    this.code = code;
  }
}

const BASE = "/api/v1/dashboard";

async function request<T>(method: string, path: string, body?: unknown, raw?: Blob): Promise<T> {
  const headers: Record<string, string> = { "X-Dashboard-Request": "1", Accept: "application/json" };
  let payload: BodyInit | undefined;
  if (raw) {
    headers["Content-Type"] = "application/octet-stream";
    payload = raw;
  } else if (body !== undefined) {
    headers["Content-Type"] = "application/json";
    payload = JSON.stringify(body);
  }

  let response: Response;
  try {
    response = await fetch(BASE + path, { method, headers, body: payload, credentials: "same-origin" });
  } catch {
    throw new ApiError(0, "network", "Couldn't reach the server. Check your connection and try again.");
  }

  if (response.status === 204) return undefined as T;
  const data = await response.json().catch(() => null);
  if (!response.ok) {
    const message =
      data?.message ??
      (response.status === 413 ? "That file is too large." : `Something went wrong (error ${response.status}).`);
    throw new ApiError(response.status, data?.error ?? "error", message);
  }
  return data as T;
}

// ------------------------------------------------------------------ types

export type Role = "superadmin" | "editor";

export interface User {
  id: string;
  username: string;
  email: string | null;
  role: Role;
  tenantId: string | null;
}

export interface Site {
  id: string;
  name: string | null;
  url: string | null;
  /** What this site's gallery items are called (site.json `terms`); default artwork/artworks. */
  terms?: { item?: string; items?: string } | null;
  /** Sections this site uses (site.json `features`); default all on. */
  features?: { prints?: boolean; shop?: boolean } | null;
}

export interface Me {
  user: User;
  sites: Site[];
}

export type DocType = "site" | "page" | "product" | "collection" | "form" | "print";

export interface DocumentMeta {
  type: DocType;
  key: string;
  version: number;
  updatedAt: string;
}

export interface DocumentWithData extends DocumentMeta {
  data: Record<string, unknown>;
}

export interface Image {
  url: string;
  width: number;
  height: number;
  alternativeText?: string;
  name?: string;
}

/** An image already on the site: uploaded, or used on artworks/prints (their titles in `usedIn`). */
export interface LibraryImage extends Image {
  usedIn: string[];
}

export interface Availability {
  status: "available" | "sold" | "unavailable";
  price?: string;
  label?: string;
}

/** A stored artwork (product document). */
export interface Artwork {
  $type: "product";
  slug: string;
  title: string;
  description?: string;
  category: string;
  material?: string;
  dateCreated?: string;
  images: Image[];
  tabs: { title: string; body: string }[];
  availability?: Availability;
  /** The painting's own size, in inches. */
  size?: { width: number; height: number; unit: "in" };
  store?: ArtworkStore;
  /** The print the website's Prints button opens (absent = automatic). */
  defaultPrint?: string;
  /** The Prints buttons are switched off for this artwork. */
  hidePrintsButton?: boolean;
  /** Where it was painted (the website's Drops map). */
  location?: { lat: number; lng: number };
  [key: string]: unknown;
}

/** One thing for sale (a Stripe product with one price). */
export interface StoreItem {
  priceCents: number;
  stripeProductId: string;
  stripePriceId: string;
  active: boolean;
}

export interface ArtworkStore {
  currency: string;
  /** The original is offered: by inquiry, or bought online when `original` is active. */
  originalAvailable?: boolean;
  /** The original's Stripe product and price, when it's sold online (`active`). */
  original: StoreItem | null;
  prints: (StoreItem & { sizeId: string; label: string })[];
}

export interface PrintSize {
  id: string;
  label: string;
  priceCents: number;
}

export interface StoreSettings {
  stripeConfigured: boolean;
  /** Local test mode: adding to the store makes up ids instead of calling Stripe. */
  stripeTestMode?: boolean;
  currency: string;
  printSizes: PrintSize[];
  /** Dollars per square inch for original-size prints. */
  originalSizeRate: number;
  /** Every painting with a size also offers a print at its own size. */
  originalSizePrints: boolean;
}

/** A print for sale: its own listing, linked to one painting. */
export interface Print {
  $type: "print";
  slug: string;
  /** The painting's slug. */
  painting: string;
  /** e.g. "Archival Limited Edition". */
  title: string;
  size: { width: number; height: number; unit: "in" };
  /** Copies in the edition; absent = open edition. */
  editionSize?: number;
  priceCents: number;
  currency?: string;
  description?: string;
  /** Mockups etc. Empty = the website uses the painting's photo. */
  images: Image[];
  forSale: boolean;
  /** Shown on the website but not buyable yet (a drop being prepared). */
  comingSoon?: boolean;
  /** Under Purchase / Coming soon, e.g. "Only available from June 1 to June 14." */
  dropDescription?: string;
  /** When a coming-soon print goes on sale by itself (UTC, e.g. "2026-12-08T17:00:00Z"). */
  releaseAt?: string;
  /** Every copy of the limited edition has sold. */
  soldOut?: boolean;
  stripe?: { active?: boolean; paymentLinkUrl?: string | null };
}

/** One shipping option buyers choose from at checkout. */
export interface ShippingSettings {
  label: string;
  amountCents: number;
  /** Shown with the option on the website (not in Stripe's checkout), e.g. where to pick up. */
  description?: string | null;
}

/** A print sale, recorded from Stripe. */
/** A print drop: shown on the website's Drops page as a map of its paintings. */
export interface Drop {
  slug: string;
  title: string;
  description?: string;
  /** Gallery item slugs, in order. */
  artworks: string[];
  createdAt?: string;
}

/** A file sent with a website form (e.g. a reference photo for a commission). */
export interface MessageFile {
  id: string;
  filename: string;
  contentType: string;
  sizeBytes: number;
}

/** One message from the website's contact, commission or inquiry forms. */
export interface FormMessage {
  id: string;
  formId: string;
  /** e.g. "Commission", "Print inquiry: Mount Pleasant". */
  formTitle: string;
  name: string | null;
  email: string | null;
  /** The form's answers, in order. */
  fields: { name: string; section?: string; value: string; attachments?: MessageFile[] }[];
  /** The page it was sent from. */
  pageUrl: string | null;
  readAt: string | null;
  createdAt: string;
}

/** The parts of an order that can be corrected in the dashboard. */
export interface OrderDetails {
  customerName: string;
  customerEmail: string;
  customerPhone: string;
  shippingAddress: { name: string; line1: string; line2: string; city: string; state: string; postal_code: string; country: string };
}

/** Page views of one painting or print: the last 7 and 30 days, and all time. */
export interface ViewCounts {
  last7: number;
  last30: number;
  total: number;
}

/** An email sent to a buyer about their order. */
export interface OrderMessage {
  id: string;
  sentTo: string;
  subject: string;
  /** As written (rich text, stored as markdown). */
  body: string;
  sentBy: string;
  sentAt: string;
}

/** A shop item sold by the unit (e.g. a spindle), picked up at the yard. */
export interface Supply {
  slug: string;
  name: string;
  description?: string;
  images?: Image[];
  specs?: { label: string; value: string }[];
  unit?: string;
  priceCents: number;
  currency?: string;
  maxQuantity?: number;
  pickupAddress?: string;
  active?: boolean;
  stripe?: { productId?: string | null; priceId?: string | null } | null;
}

export interface SupplyInput {
  name: string;
  description: string;
  images: Image[];
  specs: { label: string; value: string }[];
  unit: string;
  priceCents: number;
  maxQuantity: number;
  pickupAddress: string;
  active: boolean;
}

export interface Order {
  id: string;
  printSlug: string | null;
  printName: string;
  /** Copies bought in this checkout. */
  quantity: number;
  amountTotalCents: number;
  shippingCents: number;
  /** The shipping option they chose, e.g. "Free local pickup". */
  shippingMethod?: string | null;
  currency: string;
  customerName: string | null;
  customerEmail: string | null;
  customerPhone: string | null;
  shippingAddress: {
    name?: string | null;
    line1?: string | null;
    line2?: string | null;
    city?: string | null;
    state?: string | null;
    postal_code?: string | null;
    country?: string | null;
  } | null;
  createdAt: string;
  shippedAt: string | null;
}

export interface PrintInput {
  painting: string;
  title: string;
  size: { width: number; height: number };
  editionSize?: number;
  priceCents: number;
  description: string;
  images: Image[];
  forSale: boolean;
  comingSoon: boolean;
  dropDescription: string;
  /** UTC; only kept while comingSoon is on. */
  releaseAt?: string;
}

export interface PrintList {
  prints: Print[];
  stripeConfigured: boolean;
  stripeTestMode: boolean;
  currency: string;
  /** Shipping options at checkout, in order (empty = no shipping charge). */
  shipping: ShippingSettings[];
  /** Stripe's webhook is set up for this site, so sales are recorded as orders. */
  ordersConnected: boolean;
}

export interface Subscriber {
  email: string;
  subscribedAt: string;
}

/** What the dashboard sends when saving an artwork. */
export interface ArtworkInput {
  title: string;
  description: string;
  category: string;
  material?: string;
  dateCreated?: string;
  images: Image[];
  tabs: { title: string; body: string }[];
  availability?: Availability;
  size?: { width: number; height: number };
  /** The website's Prints buttons for this artwork (page and gallery card). */
  showPrintsButton?: boolean;
  /** Where it was painted; absent = none. */
  location?: { lat: number; lng: number };
}

export interface CollectionInfo {
  id: string;
  title: string;
  curated: boolean;
  productSlugs: string[];
  category?: string;
}

export interface ArtworkList {
  artworks: Artwork[];
  collections: CollectionInfo[];
  categories: string[];
}

/** An email to the mailing list (e.g. a print drop). The body uses the websites' rich-text markdown. */
export interface Campaign {
  subject: string;
  preheader: string;
  heading: string;
  body: string;
  image: { url: string; alt: string } | null;
  button: { label: string; url: string } | null;
}

/** An email already sent to the list. */
export interface CampaignRecord {
  id: string;
  subject: string;
  content: Campaign;
  sentBy: string;
  recipients: number;
  failed: number;
  sentAt: string;
}

export interface UserListing {
  id: string;
  username: string;
  email: string | null;
  role: Role;
  tenantId: string | null;
  createdAt: string;
}

// ------------------------------------------------------------------ endpoints

const site = (id: string) => `/sites/${encodeURIComponent(id)}`;

export const api = {
  login: (username: string, password: string) => request("POST", "/auth/login", { username, password }),
  logout: () => request("POST", "/auth/logout", {}),
  changePassword: (currentPassword: string, newPassword: string) =>
    request("POST", "/auth/password", { currentPassword, newPassword }),
  me: () => request<Me>("GET", "/me"),

  documents: (siteId: string) => request<DocumentMeta[]>("GET", `${site(siteId)}/documents`),
  document: (siteId: string, type: DocType, key: string) =>
    request<DocumentWithData>("GET", `${site(siteId)}/documents/${type}/${encodeURIComponent(key)}`),
  saveDocument: (siteId: string, type: DocType, key: string, data: unknown, baseVersion: number) =>
    request<DocumentWithData>("PUT", `${site(siteId)}/documents/${type}/${encodeURIComponent(key)}`, {
      data,
      baseVersion,
    }),

  artworks: (siteId: string) => request<ArtworkList>("GET", `${site(siteId)}/artworks`),
  createArtwork: (siteId: string, slug: string, artwork: ArtworkInput, collections: string[]) =>
    request<{ artwork: Artwork }>("POST", `${site(siteId)}/artworks`, { slug, artwork, collections }),
  updateArtwork: (siteId: string, slug: string, artwork: ArtworkInput, collections: string[]) =>
    request<{ artwork: Artwork }>("PUT", `${site(siteId)}/artworks/${encodeURIComponent(slug)}`, {
      artwork,
      collections,
    }),
  deleteArtwork: (siteId: string, slug: string) =>
    request<void>("DELETE", `${site(siteId)}/artworks/${encodeURIComponent(slug)}`),
  mailingList: (siteId: string) => request<{ subscribers: Subscriber[] }>("GET", `${site(siteId)}/mailing-list`),
  addSubscribers: (siteId: string, emails: string[]) =>
    request<{ added: number; alreadySubscribed: number; invalid: string[] }>("POST", `${site(siteId)}/mailing-list/add`, { emails }),
  removeSubscriber: (siteId: string, email: string) =>
    request<void>("POST", `${site(siteId)}/mailing-list/remove`, { email }),
  campaigns: (siteId: string) => request<{ campaigns: CampaignRecord[] }>("GET", `${site(siteId)}/mailing-list/campaigns`),
  previewCampaign: (siteId: string, campaign: Campaign) =>
    request<{ html: string; subject: string; recipients: number; testRecipient: string | null }>(
      "POST",
      `${site(siteId)}/mailing-list/campaigns/preview`,
      { campaign },
    ),
  /** `to`: another address to send the test to (else your own). */
  sendTestCampaign: (siteId: string, campaign: Campaign, to?: string) =>
    request<{ to: string }>("POST", `${site(siteId)}/mailing-list/campaigns/test`, to ? { campaign, to } : { campaign }),
  sendCampaign: (siteId: string, campaign: Campaign) =>
    request<{ id: string; recipients: number; failed: number }>("POST", `${site(siteId)}/mailing-list/campaigns/send`, {
      campaign,
    }),

  storeSettings: (siteId: string) => request<StoreSettings>("GET", `${site(siteId)}/store`),
  saveStoreSettings: (
    siteId: string,
    printSizes: { id?: string; label: string; priceCents: number }[],
    originalSizeRate?: number,
    originalSizePrints?: boolean,
  ) => request<StoreSettings>("PUT", `${site(siteId)}/store`, { printSizes, originalSizeRate, originalSizePrints }),
  /** Offer the original: by inquiry, or (with a price) bought online through Stripe. */
  setOriginalAvailable: (siteId: string, slug: string, originalAvailable: boolean, originalPriceCents?: number) =>
    request<{ store: ArtworkStore }>("PUT", `${site(siteId)}/artworks/${encodeURIComponent(slug)}/store`, {
      originalAvailable,
      originalPriceCents,
    }),

  prints: (siteId: string) => request<PrintList>("GET", `${site(siteId)}/prints`),
  setDefaultPrint: (siteId: string, painting: string, print: string | null) =>
    request<{ defaultPrint: string | null }>("PUT", `${site(siteId)}/artworks/${encodeURIComponent(painting)}/default-print`, {
      print,
    }),
  createPrint: (siteId: string, slug: string, print: PrintInput) =>
    request<{ print: Print; note?: string | null }>("POST", `${site(siteId)}/prints`, { slug, print }),
  updatePrint: (siteId: string, slug: string, print: PrintInput) =>
    request<{ print: Print; note?: string | null }>("PUT", `${site(siteId)}/prints/${encodeURIComponent(slug)}`, { print }),
  deletePrint: (siteId: string, slug: string) =>
    request<void>("DELETE", `${site(siteId)}/prints/${encodeURIComponent(slug)}`),
  saveShipping: (siteId: string, shipping: ShippingSettings[]) =>
    request<{ shipping: ShippingSettings[]; updated: number; failed: string[]; note?: string | null }>(
      "PUT",
      `${site(siteId)}/shipping`,
      { shipping },
    ),
  orders: (siteId: string) => request<{ orders: Order[]; connected: boolean }>("GET", `${site(siteId)}/orders`),
  setShipped: (siteId: string, id: string, shipped: boolean) =>
    request<void>("PUT", `${site(siteId)}/orders/${encodeURIComponent(id)}`, { shipped }),
  orderMessages: (siteId: string, id: string) =>
    request<{ messages: OrderMessage[] }>("GET", `${site(siteId)}/orders/${encodeURIComponent(id)}/messages`),
  sendOrderMessage: (siteId: string, id: string, subject: string, body: string) =>
    request<{ message: OrderMessage }>("POST", `${site(siteId)}/orders/${encodeURIComponent(id)}/messages`, { subject, body }),
  updateOrder: (siteId: string, id: string, details: OrderDetails) =>
    request<void>("PUT", `${site(siteId)}/orders/${encodeURIComponent(id)}`, { details }),
  supplies: (siteId: string) => request<{ supplies: Supply[]; stripeConfigured: boolean }>("GET", `${site(siteId)}/supplies`),
  saveSupply: (siteId: string, slug: string, supply: SupplyInput) =>
    request<{ supply: Supply }>("PUT", `${site(siteId)}/supplies/${encodeURIComponent(slug)}`, { supply }),
  /** Page views of every painting and print, by slug. */
  views: (siteId: string) => request<{ artworks: Record<string, ViewCounts>; prints: Record<string, ViewCounts> }>("GET", `${site(siteId)}/views`),
  /** The home page cover pictures, in order (an empty list removes the cover). */
  setHomeCover: (siteId: string, images: Image[]) =>
    request<{ cover: unknown }>("PUT", `${site(siteId)}/home-cover`, {
      images: images.map((image) => ({
        url: image.url,
        width: image.width,
        height: image.height,
        alternativeText: image.alternativeText,
        name: image.name,
      })),
    }),
  drops: (siteId: string) => request<{ drops: Drop[] }>("GET", `${site(siteId)}/drops`),
  saveDrop: (siteId: string, slug: string, drop: { title: string; description: string; artworks: string[] }) =>
    request<{ drop: Drop }>("PUT", `${site(siteId)}/drops/${encodeURIComponent(slug)}`, { drop }),
  deleteDrop: (siteId: string, slug: string) => request<void>("DELETE", `${site(siteId)}/drops/${encodeURIComponent(slug)}`),
  messages: (siteId: string) => request<{ messages: FormMessage[] }>("GET", `${site(siteId)}/messages`),
  setMessageRead: (siteId: string, id: string, read: boolean) =>
    request<void>("PUT", `${site(siteId)}/messages/${encodeURIComponent(id)}`, { read }),
  deleteMessage: (siteId: string, id: string) => request<void>("DELETE", `${site(siteId)}/messages/${encodeURIComponent(id)}`),
  /** Where a file sent with a message opens (signed-in only, same origin). */
  messageFileUrl: (siteId: string, id: string, fileId: string) =>
    `${BASE}${site(siteId)}/messages/${encodeURIComponent(id)}/files/${encodeURIComponent(fileId)}`,
  removeFromStore: (siteId: string, slug: string) =>
    request<{ store: ArtworkStore }>("DELETE", `${site(siteId)}/artworks/${encodeURIComponent(slug)}/store`),

  mediaLibrary: (siteId: string) => request<{ images: LibraryImage[] }>("GET", `${site(siteId)}/media`),
  uploadImage: (siteId: string, file: Blob, name: string) =>
    request<Image>("POST", `${site(siteId)}/media?name=${encodeURIComponent(name)}`, undefined, file),

  accounts: () => request<{ users: UserListing[] }>("GET", "/admin/accounts"),
  createUser: (username: string, password: string, siteId: string, email: string) =>
    request<{ user: User }>("POST", "/admin/users", { username, password, siteId, email: email || undefined }),
  resetPassword: (id: string, password: string) => request("PUT", `/admin/users/${id}/password`, { password }),
  removeUser: (id: string) => request<void>("DELETE", `/admin/users/${id}`),
};
