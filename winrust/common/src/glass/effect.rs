//! One node of an effect graph for the system compositor: it only has to be told which Direct2D effect it is and what
//! its properties are.
use windows::Foundation::{IPropertyValue, PropertyValue};
use windows::Graphics::Effects::{IGraphicsEffect, IGraphicsEffect_Impl, IGraphicsEffectSource, IGraphicsEffectSource_Impl};
use windows::Win32::Foundation::E_INVALIDARG;
use windows::Win32::Graphics::Direct2D::CLSID_D2D1Saturation;
use windows::Win32::System::WinRT::Graphics::Direct2D::{GRAPHICS_EFFECT_PROPERTY_MAPPING, IGraphicsEffectD2D1Interop, IGraphicsEffectD2D1Interop_Impl};
use windows_core::{GUID, HSTRING, Interface, PCWSTR, Result, implement};

/// More or less colour: 1 leaves the picture as it is.
#[implement(IGraphicsEffect, IGraphicsEffectSource, IGraphicsEffectD2D1Interop)]
pub(super) struct Saturation(pub(super) IGraphicsEffectSource, pub(super) f32);

impl IGraphicsEffect_Impl for Saturation_Impl {
    fn Name(&self) -> Result<HSTRING> { Ok(HSTRING::new()) }
    fn SetName(&self, _: &HSTRING) -> Result<()> { Ok(()) }
}
impl IGraphicsEffectSource_Impl for Saturation_Impl {}
impl IGraphicsEffectD2D1Interop_Impl for Saturation_Impl {
    fn GetEffectId(&self) -> Result<GUID> { Ok(CLSID_D2D1Saturation) }
    fn GetNamedPropertyMapping(&self, _: &PCWSTR, _: *mut u32, _: *mut GRAPHICS_EFFECT_PROPERTY_MAPPING) -> Result<()> { Err(E_INVALIDARG.into()) }
    fn GetPropertyCount(&self) -> Result<u32> { Ok(1) }
    fn GetProperty(&self, _: u32) -> Result<IPropertyValue> { PropertyValue::CreateSingle(self.1)?.cast() }
    fn GetSource(&self, _: u32) -> Result<IGraphicsEffectSource> { Ok(self.0.clone()) }
    fn GetSourceCount(&self) -> Result<u32> { Ok(1) }
}
