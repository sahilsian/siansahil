// Shapes of the documents served by the content server.
// Source of truth: server/content/README.md.

import type { StrapiImage } from "@/components/image";
import type { Fields } from "@/hooks/useFormControl.ts";

export type Image = StrapiImage;

export interface NavItem {
    label: string;
    to: string;
    external?: boolean;
    search?: { collection?: string };
}

/** Every word of UI copy a head renders that isn't page content. */
export interface SiteLabels {
    back: string;
    search: string;
    searchPlaceholder: string;
    reset: string;
    purchase: string;
    available: string;
    sold: string;
    soldOut: string;
    unavailable: string;
    prints: string;
    printsFrom: string;
    originalAvailable: string;
    originalSold: string;
    size: string;
    price: string;
    customPrinting: string;
    customPrintingFeatures: string[];
    varies: string;
    inquire: string;
    remove: string;
    of: string;
    enlargeImage: string;
    noResults: string;
    noPrintablePaintings: string;
    selected: string;
    showImage: string;
    /** Breadcrumb root on artwork pages. */
    gallery?: string;
    /** Line above the list of print sizes on an artwork page. */
    availableInPrints?: string;
    /** Artwork page line after the prints list when the original is available; followed by the inquire link. */
    originalAlsoAvailable?: string;
    /** "15 copies" in a limited edition. */
    copies?: string;
    /** Artwork page print buttons: "24 x 36 (Limited)". */
    limited?: string;
    /** Print page: "Limited edition of 15 copies". */
    limitedEdition?: string;
    /** Print page size buttons: "24 x 36 · Limited edition of 15" / "8 x 10 · Open edition". */
    editionOf?: string;
    openEdition?: string;
    /** Print page: the checkout button. */
    buy?: string;
    /** Prints not on sale yet (an upcoming drop), in place of Buy. */
    comingSoon?: string;
    /** Print page, under Coming soon: the title over the notify-me email field, its button and the thank-you line. */
    notifyPlaceholder?: string;
    notifySubmit?: string;
    notifySuccess?: string;
    /** The menu link to the print drops page (default "Print Drops"). */
    drops?: string;
    /** Artwork page: the Prints button on a painting in a drop (default "{year} Drop", e.g. "2026 Drop"). */
    artworkDropButton?: string;
    /** Home page hero: the white button to the newest drop (default "Prints"). */
    heroDropButton?: string;
    /** Print page, under Coming soon: the title over the signup. */
    printsComingSoon?: string;
    /** Gallery card button for paintings with prints on sale. */
    printsAvailable?: string;
    /** Painting page line under the description when the original can't be bought. */
    originalUnavailable?: string;
    /** Print page: heading over the shipping options ("Shipping & pickup"), and "Free" for a free one. */
    shippingOptions?: string;
    free?: string;
    /** Print page: the quantity picker and its buttons. */
    quantity?: string;
    decreaseQuantity?: string;
    increaseQuantity?: string;
    /** Print page: photo arrows. */
    previousImage?: string;
    nextImage?: string;
    /** Print page: Purchase couldn't open checkout. */
    checkoutError?: string;
    /** Artwork page: the button that buys the original online (default "Buy original"). */
    buyOriginal?: string;
    /** Print page: link back to the painting. */
    viewPainting?: string;
    /** Prints page: shown when nothing is for sale. */
    noPrints?: string;
    /** Shop item pages (all optional): "Shop", "Supply", "Pickup only", "Tax added at checkout",
     *  "Checkout", "Not available right now." */
    shop?: string;
    supplyKicker?: string;
    pickupOnly?: string;
    pickupAt?: string;
    taxAtCheckout?: string;
    checkout?: string;
    notAvailable?: string;
    /** Project gallery: the button that shows more photos (default "Show more"). */
    showMore?: string;
    /** Prints page cards: the word before the lowest price (default "From", as in "From $40"). */
    printCardFrom?: string;
    /** Line under "Original Available" on the prints page; followed by the inquire link. */
    originalAvailableNote?: string;
    /** Inquiry pop-up's starting message when theme.itemInquiry is on; {title} = the item's name. */
    inquiryMessage?: string;
    /** /order-complete, where buyers land after paying for a print. */
    orderThanksTitle?: string;
    orderThanksBody?: string;
    /** Completion box on /order-complete. */
    orderComplete?: string;
    orderEmailSoon?: string;
    orderConfirmation?: string;
    /** "Have any questions?", above the Contact button. */
    orderQuestions?: string;
    contact?: string;
    /** "or send me an email at"; followed by contactEmail. */
    orContactEmail?: string;
    /** Shown on the thank-you page; hidden when unset. */
    contactEmail?: string;
    surveyThanks?: string;
    backToGallery?: string;
    downloadOrder?: string;
}

export interface SiteMessages {
    notFound: string;
    loadError: string;
    collectionError: string;
    formInvalid: string;
    formError: string;
    formSuccessDefault: string;
    fieldNotSupported: string;
}

export interface SiteDoc {
    $type: "site";
    name: string;
    url: string;
    /** Print drops, newest first (added by the server); any at all adds a Drops link to the menu. */
    drops?: { slug: string; title: string }[];
    /** The site sells prints (some print exists): the menu gets a Prints link. */
    hasPrints?: boolean;
    locale: string;
    currency: string;
    contact: { email: string };
    social: { instagram?: { handle: string; url: string } };
    /**
     * How this site looks. Every site runs the same code; anything that should
     * differ between sites is set here (missing values fall back to the defaults).
     */
    theme: {
        /** See src/lib/theme.ts for the keys, e.g. paper, border, link, buttonBackground. */
        colors: Record<string, string>;
        /** heading defaults to body; stylesheet loads the web fonts (e.g. a Google Fonts URL). */
        fonts: { body: string; heading?: string; stylesheet?: string };
        /**
         * Home page hero: "photo" (default) = a full rectangular photo beside the text;
         * "cutout" = a transparent cut-out photo anchored to the bottom right behind the text.
         */
        hero?: "cutout" | "photo";
        /** Gallery cards show the price / Sold / Unavailable under the title (default true). */
        galleryStatus?: boolean;
        /** Every item's page has an Inquire button (e.g. events to book), not just available works. */
        itemInquiry?: boolean;
        /**
         * Gallery item page: "side" (default) = photo beside the text;
         * "stacked" = one large photo across the page with the text underneath.
         */
        productLayout?: "side" | "stacked";
    };
    /** What this site's gallery items are called (default "artwork" / "artworks"), e.g. "event" / "events". */
    terms?: { item?: string; items?: string };
    /** Dashboard sections a site doesn't use (default all on). */
    features?: { prints?: boolean };
    seo: {
        siteName: string;
        title: string;
        description: string;
        keywords: string;
        ogImage: Image;
        robots: "index,follow" | "noindex,nofollow";
        titleTemplate: string;
    };
    favicons: { png96: string; svg: string; ico: string; appleTouch: string; manifest: string };
    nav: {
        header: { title: string; items: NavItem[] };
        footer: { title: string; description: string; groups: { title: string; items: NavItem[] }[] };
    };
    /** null when the tenant has no mailing list. */
    mailing: null | {
        formId: string;
        title: string;
        description: string;
        consentPrefix: string;
        consentLink: { label: string; to: string };
    };
    labels: SiteLabels;
    messages: SiteMessages;
    integrations: {
        shopify: { printClubHandle: string };
        email: { recipient: string; fromName: string };
        /** Google Ads conversion tracking (lead forms report a conversion when sent). */
        googleAds?: { id: string; conversionLabel?: string };
    };
    /** Print sizes set in the dashboard Store page. */
    store?: { printSizes?: { id: string; label: string; priceCents: number }[] };
}

export interface PageSeo {
    title: string;
    description: string;
    keywords?: string;
    ogImage?: Image;
    robots?: string;
}

export interface ButtonDoc {
    label: string;
    variant: "primary" | "secondary";
    to: string;
    search?: { collection?: string };
}

/**
 * Two columns, text and image, side by side and vertically centred; each column is
 * at least 357px wide, so they stack on phones. Put several in a row to stack sections,
 * with `reverse` to alternate which side the image is on.
 */
export interface ColBlock {
    type: "col";
    title?: string;
    /** Markdown. */
    body: string;
    image: Image;
    /** Image on the left instead of the right. */
    reverse?: boolean;
    primary?: ButtonDoc;
    secondary?: ButtonDoc;
    /** "screen" (default on the home page): at least the viewport's height on laptops and up. */
    height?: "screen" | "auto";
}

export interface PrintClubBlock {
    type: "printClub";
    subscriptionHandle: string;
    intro: { headline: string; paragraphs: string[]; image: Image; ctaLabel: string };
    announcement: {
        headlineLines: string[];
        price: { prefix: string; amount: string; note: string };
        ctaLabel: string;
    };
    details: { title: string; body: string; benefitsTitle: string; benefits: string[] };
    closing: { headline: string; ctaLabel: string };
}

export interface FaqItem {
    question: string;
    answer: string;
}

/** A group of questions, e.g. "Prints" or "Commissions". */
export interface FaqCategory {
    title: string;
    items: FaqItem[];
}

/** Questions grouped into categories (older pages: one plain `items` list). */
export interface FaqBlock {
    type: "faq";
    /** A heading above the questions (e.g. on a home page). */
    title?: string;
    /** Its section's id on the page, e.g. "faq". */
    anchor?: string;
    categories?: FaqCategory[];
    items?: FaqItem[];
}

export type Block =
    | {
          type: "hero";
          title: string;
          description: string;
          primary: ButtonDoc;
          secondary: ButtonDoc;
          /** Required unless heroVideo is set. */
          heroImage?: Image;
          /** Plays (muted, looping) in place of heroImage, centre-cropped to the same frame; heroImage (if any) is its poster. */
          heroVideo?: { url: string; type?: string };
          /** The round avatar beside the name; left out = no avatar. */
          profileImage?: Image;
      }
    | { type: "collection"; defaultCollection: string; views: { id: string; columns: number }[] }
    | { type: "imageText"; image: Image; imagePosition: "start" | "end"; body: string }
    | ColBlock
    | FaqBlock
    | { type: "richText"; body: string }
    | { type: "form"; formId: string; /** Its section's id on the page, e.g. "quote" (for "#quote" links). */ anchor?: string }
    | GalleryBlock
    | PrintClubBlock;

/** Building supplies sold by the unit (e.g. spindles), at one price, picked up at the yard. */
export interface SupplyDoc {
    $type: "supply";
    slug: string;
    name: string;
    description?: string;
    images: Image[];
    specs: { label: string; value: string }[];
    /** What one is called, e.g. "spindle". */
    unit: string;
    priceCents: number;
    currency: string;
    maxQuantity: number;
    pickupAddress: string;
    active: boolean;
}

/** A grid of project photos, e.g. a contractor's recent work. */
export interface GalleryBlock {
    type: "gallery";
    title?: string;
    /** Its section's id on the page, e.g. "projects" (for "#projects" links). */
    anchor?: string;
    images: Image[];
}

export interface FormDoc {
    $type: "form";
    id: string;
    title: string;
    description: string;
    successMessage?: string;
    errorMessage?: string;
    fullWidth?: boolean;
    image?: Image;
    fields: Fields[];
}

export interface CollectionSummary {
    id: string;
    title: string;
    description: string;
}

export interface ProductSummary {
    slug: string;
    title: string;
    category: string;
    image: Image;
    dateCreated?: string;
    shopifyHandle?: string;
    availability?: Availability;
    store?: ArtworkStore;
    /** A print of this painting can be bought now (card shows "Prints Available"). */
    printsAvailable?: boolean;
    /** The smallest such print, where that button goes. */
    printSlug?: string;
    /** The print the Prints page's card opens (on sale, else coming soon, else sold out). */
    printPageSlug?: string;
    /** Its lowest print price, for "From $40" on the Prints page. */
    printFromCents?: number;
    printCurrency?: string;
}

export interface CollectionDoc extends CollectionSummary {
    $type: "collection";
    seo: PageSeo;
    products: ProductSummary[];
}

/** The home page's full-screen cover: pictures that take turns, and one button (set in the dashboard). */
export interface PageCover {
    images?: Image[];
    /** Older covers: a single picture. */
    image?: Image;
    label: string;
    to: string;
}

export interface PageDoc {
    $type: "page";
    slug: string;
    seo: PageSeo;
    cover?: PageCover;
    layout?: { title: string; description: string };
    blocks: Block[];
    included: { forms: Record<string, FormDoc>; collections: Record<string, Omit<CollectionDoc, "products">> };
}

export interface ProductDoc {
    $type: "product";
    slug: string;
    title: string;
    category: string;
    description: string;
    images: Image[];
    ogImage?: Image;
    tabs: { title: string; body: string }[];
    material?: string;
    dateCreated?: string;
    shopifyHandle?: string;
    availability?: Availability;
    store?: ArtworkStore;
    /** Prints of this painting that are for sale (each is its own listing), limited editions first. */
    prints?: PrintLink[];
    /** The print the Prints button opens, chosen in the dashboard (absent = automatic). */
    defaultPrint?: string;
    /** The Prints buttons are switched off for this artwork in the dashboard. */
    hidePrintsButton?: boolean;
    /** The newest print drop it's in (from the server), e.g. { slug: "2026", title: "2026 Plein Air…" }. */
    drop?: { slug: string; title: string };
}

/** A print drop: its paintings in order, each with a map location when set. */
export interface DropDoc {
    slug: string;
    title: string;
    description?: string | null;
    artworks: {
        slug: string;
        title: string;
        image: { url: string; width: number; height: number; alternativeText?: string | null } | null;
        location?: { lat: number; lng: number };
    }[];
}

/** A print as linked from its painting's page. */
export interface PrintLink {
    slug: string;
    title: string;
    size: { width: number; height: number; unit: "in" };
    /** "24 x 36" */
    sizeLabel: string;
    editionSize?: number;
    /** Every copy of the limited edition has sold. */
    soldOut?: boolean;
    /** Shown, but not buyable until the drop (no `buyUrl`). */
    comingSoon?: boolean;
    /** Under Purchase / Coming soon, e.g. "Only available from June 1 to June 14." */
    dropDescription?: string;
    /** The painting's default print: what its Prints button opens. */
    isDefault?: boolean;
}

/** A shipping option offered at checkout, e.g. "Free local pickup" with where to pick up. */
export interface ShippingOption {
    label: string;
    amountCents: number;
    description?: string | null;
}

/** A finished checkout, for the thank-you page (GET /checkout/{site}/sessions/{id}). */
export interface OrderConfirmation {
    /** Short order reference, e.g. "A1B2C3D4". */
    reference: string;
    paid: boolean;
    print: { slug: string; name: string; image: Image | null } | null;
    quantity: number;
    currency: string;
    subtotalCents: number;
    shippingCents: number;
    /** The shipping option chosen, e.g. "Free local pickup". */
    shippingMethod?: string | null;
    /** That option's description, e.g. where to pick up. */
    shippingDescription?: string | null;
    taxCents: number;
    totalCents: number;
    email: string | null;
    /** When the checkout started, in unix seconds. */
    created?: number | null;
    shipTo: { name?: string | null; line1?: string | null; line2?: string | null; city?: string | null; state?: string | null; postal_code?: string | null; country?: string | null } | null;
}

/** "How did you hear about us?" (GET /survey/{site}). */
export interface Survey {
    question: string;
    options: string[];
}

/** One size option on a print page: another print of the same painting. */
export interface PrintOption {
    slug: string;
    /** "24 x 36" */
    sizeLabel: string;
    /** Copies in a limited edition; absent = open edition. */
    editionSize?: number;
    priceCents: number;
    soldOut: boolean;
    comingSoon: boolean;
}

/** A print listing (GET /prints, /prints/{slug}). */
export interface PrintDoc extends PrintLink {
    $type: "print";
    painting: string;
    priceCents: number;
    currency: string;
    description?: string;
    /** Mockups etc.; empty = use the painting's photo. */
    images: Image[];
    forSale: boolean;
    /** Stripe checkout page; absent when it can't be bought online (then: inquire). */
    buyUrl?: string;
    /** Can be bought online now (the print page's Purchase button). */
    purchasable?: boolean;
    /** Print page only: this painting's prints for sale, smallest first (the size options). */
    options?: PrintOption[];
    /** Print page only: most copies one checkout may buy (what's left of a limited edition, capped). */
    maxQuantity?: number;
    /** Print page only: the shipping options buyers choose from at checkout, in order. */
    shipping?: ShippingOption[];
    /** "Mount Pleasant | Archival Limited Edition 24 x 36" */
    name: string;
    artwork: { slug: string; title: string; image: Image | null };
}

/** One thing for sale: a Stripe product with one price (set from the dashboard). */
export interface StoreItem {
    priceCents: number;
    stripeProductId: string;
    stripePriceId: string;
    active: boolean;
}

/** What an artwork sells. Inactive items are no longer for sale. */
export interface ArtworkStore {
    currency: string;
    /** The original is offered: by inquiry, or bought online when `original` is active. */
    originalAvailable?: boolean;
    /** The original's price when it's sold online (`active`). */
    original: StoreItem | null;
    prints: (StoreItem & { sizeId: string; label: string })[];
}

/** A work sold outside the store, e.g. privately. */
export interface Availability {
    status: "available" | "sold" | "unavailable";
    price?: string;
    label?: string;
}
