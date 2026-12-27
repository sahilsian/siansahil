import DropdownInput from "@/components/dropdownInput";
import {DropdownOptionProps} from "@/components/dropdownInput/option.tsx";

interface CategoryInputProps {
    value: string
    handleChange: (e:any) => void
    disabled: boolean
    options: DropdownOptionProps[]
}
const CategoryInput = ({value, handleChange, disabled, options}:CategoryInputProps) => {
    return (
        <div className={` ${disabled && "bg-[var(--color-disabled)] text-[var(--color-muted)]"} transition-all w-[5.625rem] px-[0.375rem] py-[0.25rem] border-b-1 border-[var(--color-border)]`}>
            <DropdownInput className={"w-full truncate outline-none"} value={value} handleChange={handleChange} disabled={disabled} options={options}>
            </DropdownInput>
        </div>
    )
}

export default CategoryInput