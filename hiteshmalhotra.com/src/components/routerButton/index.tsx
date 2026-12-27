import Icon from "../Icon";
import Typography from "../typography";
import { ButtonType, getButtonType } from "./button";
import { Link } from "@tanstack/react-router";
import {useAppState} from "@/hooks/useAppState.ts";
import {isPlainHref} from "@/lib/links.ts";

export interface ButtonData {
    id: number;
    variant: ButtonType;
    label: string;
    target: "internal" | "external";
    route: string | null;
    // Query params for internal routes, e.g. { collection: "gallery" } on /products
    search?: Record<string, string>;
    icon?: {
        component: React.ReactElement<React.SVGProps<SVGSVGElement>>;
        size: "small" | "medium" | "large";
    } | null;
}

interface Props {
    button: ButtonData;
    onClick?: () => void;
    disabled?: boolean;
}

const Button = ({ button, onClick, disabled }: Props) => {
    const { variant, icon, label, route, target, search } = button;
    const classes = getButtonType(variant);
    const ctx = useAppState()
    // Action
    if (onClick) {
        return (
            <button
                type="button"
                onClick={onClick}
                disabled={disabled}
                className={`${classes} ${ctx.isProcessing && "bg-[var(--color-disabled)] text-[var(--color-muted)]"} ${disabled ? "opacity-50 !cursor-not-allowed" : ""}`}
            >
                {icon && <Icon size={icon.size} icon={icon.component} />}
                <Typography button={variant === "primary"} level="button" value={label} className={disabled ? "!cursor-not-allowed" : ""} />
            </button>
        );
    }

    // Phone, email, or a section of a page ("#quote"): a plain link, opened in place.
    if (route && isPlainHref(route)) {
        return (
            <a href={route} className={`${classes} ${ctx.isProcessing && "bg-[var(--color-disabled)] text-[var(--color-muted)]"}`}>
                {icon && <Icon size={icon.size} icon={icon.component} />}
                <Typography button={variant === "primary"} level="button" value={label} />
            </a>
        );
    }

    // External
    if (target === "external" && route) {
        return (
            <a href={route} target="_blank" rel="noopener noreferrer">
                <button className={`${classes} ${ctx.isProcessing && "bg-[var(--color-disabled)] text-[var(--color-muted)]"}`}>
                    {icon && <Icon size={icon.size} icon={icon.component} />}
                    <Typography button={variant === "primary"} level="button" value={label} />
                </button>
            </a>
        );
    }

    // Internal
    return (
        <Link to={route || "/"} search={search || {}}>
            <button className={`${classes}  ${ctx.isProcessing && "bg-[var(--color-disabled)] text-[var(--color-muted)]"}`}>
                {icon && <Icon size={icon.size} icon={icon.component} />}
                <Typography button={variant === "primary"} level="button" value={label} />
            </button>
        </Link>
    );
};

export default Button;
