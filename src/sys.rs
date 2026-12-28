//! Windows x64 and C runtime interfaces used by the editor.
use crate::{DialogProc, RecordWriter};
use core::ffi::c_void;

// Windows x64 uses the same calling convention for these callbacks as the
// desktop host. Keep their signatures checked at each registration site.
pub type WindowEnumerator = unsafe extern "C" fn(*mut c_void, i64) -> i32;
pub type MonitorEnumerator =
    unsafe extern "C" fn(*mut c_void, *mut c_void, *mut tagRECT, i64) -> i32;
pub type SubclassProc = unsafe extern "C" fn(*mut c_void, u32, u64, i64, u64, u64) -> i64;
pub type TimerProc = unsafe extern "C" fn(*mut c_void, u32, u64, u32);

#[repr(C)]
#[derive(Copy, Clone)]
pub struct D2D1_FACTORY_OPTIONS {
    pub debugLevel: i32,
}
#[repr(C)]
#[derive(Copy, Clone, Default)]
pub struct D2D1_PIXEL_FORMAT {
    pub format: i32,
    pub alphaMode: i32,
}
#[repr(C)]
#[derive(Copy, Clone, Default)]
pub struct D2D1_RENDER_TARGET_PROPERTIES {
    pub type_: i32,
    pub pixelFormat: D2D1_PIXEL_FORMAT,
    pub dpiX: f32,
    pub dpiY: f32,
    pub usage: i32,
    pub minLevel: i32,
}
#[repr(C)]
#[derive(Copy, Clone)]
pub struct D2D_MATRIX_3X2_FPart0Part0 {
    pub m11: f32,
    pub m12: f32,
    pub m21: f32,
    pub m22: f32,
    pub dx: f32,
    pub dy: f32,
}
#[repr(C)]
#[derive(Copy, Clone)]
pub struct D2D_MATRIX_3X2_FPart0Part1 {
    pub _11: f32,
    pub _12: f32,
    pub _21: f32,
    pub _22: f32,
    pub _31: f32,
    pub _32: f32,
}
#[repr(C)]
#[derive(Copy, Clone)]
pub union D2D_MATRIX_3X2_FPart0 {
    pub anon: D2D_MATRIX_3X2_FPart0Part0,
    pub second: D2D_MATRIX_3X2_FPart0Part1,
    pub m: [[f32; 2]; 3],
}
#[repr(C)]
#[derive(Copy, Clone)]
pub struct D2D_MATRIX_3X2_F {
    pub anon: D2D_MATRIX_3X2_FPart0,
}
#[repr(C)]
#[derive(Copy, Clone, Default)]
pub struct D2D_SIZE_F {
    pub width: f32,
    pub height: f32,
}
#[repr(C)]
#[derive(Copy, Clone)]
pub struct IMFActivate {
    pub lpVtbl: *mut IMFActivateVtbl,
}
#[repr(C)]
#[derive(Copy, Clone)]
pub struct IMFActivateVtbl {
    pub QueryInterface: *mut c_void,
    pub AddRef: *mut c_void,
    pub Release: *mut c_void,
    pub GetItem: *mut c_void,
    pub GetItemType: *mut c_void,
    pub CompareItem: *mut c_void,
    pub Compare: *mut c_void,
    pub GetUINT32: *mut c_void,
    pub GetUINT64: *mut c_void,
    pub GetDouble: *mut c_void,
    pub GetGUID: *mut c_void,
    pub GetStringLength: *mut c_void,
    pub GetString: *mut c_void,
    pub GetAllocatedString: *mut c_void,
    pub GetBlobSize: *mut c_void,
    pub GetBlob: *mut c_void,
    pub GetAllocatedBlob: *mut c_void,
    pub GetUnknown: *mut c_void,
    pub SetItem: *mut c_void,
    pub DeleteItem: *mut c_void,
    pub DeleteAllItems: *mut c_void,
    pub SetUINT32: *mut c_void,
    pub SetUINT64: *mut c_void,
    pub SetDouble: *mut c_void,
    pub SetGUID: *mut c_void,
    pub SetString: *mut c_void,
    pub SetBlob: *mut c_void,
    pub SetUnknown: *mut c_void,
    pub LockStore: *mut c_void,
    pub UnlockStore: *mut c_void,
    pub GetCount: *mut c_void,
    pub GetItemByIndex: *mut c_void,
    pub CopyAllItems: *mut c_void,
    pub ActivateObject:
        unsafe extern "system" fn(*mut IMFActivate, *const _GUID, *mut *mut c_void) -> i32,
    pub ShutdownObject: unsafe extern "system" fn(*mut IMFActivate) -> i32,
    pub DetachObject: unsafe extern "system" fn(*mut IMFActivate) -> i32,
}
#[repr(C)]
#[derive(Copy, Clone)]
pub struct IMFAttributes {
    pub lpVtbl: *mut IMFAttributesVtbl,
}
#[repr(C)]
#[derive(Copy, Clone)]
pub struct IMFByteStream {
    pub lpVtbl: *mut IMFByteStreamVtbl,
}
#[repr(C)]
#[derive(Copy, Clone)]
pub struct IMFByteStreamVtbl {
    pub QueryInterface: *mut c_void,
    pub AddRef: *mut c_void,
    pub Release: unsafe extern "system" fn(*mut IMFByteStream) -> u32,
    pub GetCapabilities: *mut c_void,
    pub GetLength: unsafe extern "system" fn(*mut IMFByteStream, *mut u64) -> i32,
    pub SetLength: *mut c_void,
    pub GetCurrentPosition: *mut c_void,
    pub SetCurrentPosition: unsafe extern "system" fn(*mut IMFByteStream, u64) -> i32,
    pub IsEndOfStream: *mut c_void,
    pub Read: *mut c_void,
    pub BeginRead: *mut c_void,
    pub EndRead: *mut c_void,
    pub Write: unsafe extern "system" fn(*mut IMFByteStream, *mut u8, u32, *mut u32) -> i32,
    pub BeginWrite: *mut c_void,
    pub EndWrite: *mut c_void,
    pub Seek: *mut c_void,
    pub Flush: unsafe extern "system" fn(*mut IMFByteStream) -> i32,
    pub Close: unsafe extern "system" fn(*mut IMFByteStream) -> i32,
}
#[repr(C)]
#[derive(Copy, Clone)]
pub struct IMFCollection {
    pub lpVtbl: *mut IMFCollectionVtbl,
}
#[repr(C)]
#[derive(Copy, Clone)]
pub struct IMFCollectionVtbl {
    pub QueryInterface: *mut c_void,
    pub AddRef: *mut c_void,
    pub Release: *mut c_void,
    pub GetElementCount: *mut c_void,
    pub GetElement: *mut c_void,
    pub AddElement: *mut c_void,
    pub RemoveElement: *mut c_void,
    pub InsertElementAt: *mut c_void,
    pub RemoveAllElements: *mut c_void,
}
#[repr(C)]
#[derive(Copy, Clone)]
pub struct IMFMediaBuffer {
    pub lpVtbl: *mut IMFMediaBufferVtbl,
}
#[repr(C)]
#[derive(Copy, Clone)]
pub struct IMFMediaBufferVtbl {
    pub QueryInterface: *mut c_void,
    pub AddRef: *mut c_void,
    pub Release: unsafe extern "system" fn(*mut IMFMediaBuffer) -> u32,
    pub Lock:
        unsafe extern "system" fn(*mut IMFMediaBuffer, *mut *mut u8, *mut u32, *mut u32) -> i32,
    pub Unlock: unsafe extern "system" fn(*mut IMFMediaBuffer) -> i32,
    pub GetCurrentLength: *mut c_void,
    pub SetCurrentLength: unsafe extern "system" fn(*mut IMFMediaBuffer, u32) -> i32,
    pub GetMaxLength: *mut c_void,
}
#[repr(C)]
#[derive(Copy, Clone)]
pub struct IMFMediaType {
    pub lpVtbl: *mut IMFMediaTypeVtbl,
}
#[repr(C)]
#[derive(Copy, Clone)]
pub struct IMFMediaTypeVtbl {
    pub QueryInterface: *mut c_void,
    pub AddRef: *mut c_void,
    pub Release: unsafe extern "system" fn(*mut IMFMediaType) -> u32,
    pub GetItem: *mut c_void,
    pub GetItemType: *mut c_void,
    pub CompareItem: *mut c_void,
    pub Compare: *mut c_void,
    pub GetUINT32: *mut c_void,
    pub GetUINT64: *mut c_void,
    pub GetDouble: *mut c_void,
    pub GetGUID: *mut c_void,
    pub GetStringLength: *mut c_void,
    pub GetString: *mut c_void,
    pub GetAllocatedString: *mut c_void,
    pub GetBlobSize: *mut c_void,
    pub GetBlob: *mut c_void,
    pub GetAllocatedBlob: *mut c_void,
    pub GetUnknown: *mut c_void,
    pub SetItem: *mut c_void,
    pub DeleteItem: *mut c_void,
    pub DeleteAllItems: *mut c_void,
    pub SetUINT32: unsafe extern "system" fn(*mut IMFMediaType, *const _GUID, u32) -> i32,
    pub SetUINT64: unsafe extern "system" fn(*mut IMFMediaType, *const _GUID, u64) -> i32,
    pub SetDouble: *mut c_void,
    pub SetGUID: unsafe extern "system" fn(*mut IMFMediaType, *const _GUID, *const _GUID) -> i32,
    pub SetString: *mut c_void,
    pub SetBlob: *mut c_void,
    pub SetUnknown: *mut c_void,
    pub LockStore: *mut c_void,
    pub UnlockStore: *mut c_void,
    pub GetCount: *mut c_void,
    pub GetItemByIndex: *mut c_void,
    pub CopyAllItems: *mut c_void,
    pub GetMajorType: *mut c_void,
    pub IsCompressedFormat: *mut c_void,
    pub IsEqual: *mut c_void,
    pub GetRepresentation: *mut c_void,
    pub FreeRepresentation: *mut c_void,
}
#[repr(C)]
#[derive(Copy, Clone)]
pub struct IMFSample {
    pub lpVtbl: *mut IMFSampleVtbl,
}
#[repr(C)]
#[derive(Copy, Clone)]
pub struct IMFSampleVtbl {
    pub QueryInterface: *mut c_void,
    pub AddRef: *mut c_void,
    pub Release: unsafe extern "system" fn(*mut IMFSample) -> u32,
    pub GetItem: *mut c_void,
    pub GetItemType: *mut c_void,
    pub CompareItem: *mut c_void,
    pub Compare: *mut c_void,
    pub GetUINT32: *mut c_void,
    pub GetUINT64: *mut c_void,
    pub GetDouble: *mut c_void,
    pub GetGUID: *mut c_void,
    pub GetStringLength: *mut c_void,
    pub GetString: *mut c_void,
    pub GetAllocatedString: *mut c_void,
    pub GetBlobSize: *mut c_void,
    pub GetBlob: *mut c_void,
    pub GetAllocatedBlob: *mut c_void,
    pub GetUnknown: *mut c_void,
    pub SetItem: *mut c_void,
    pub DeleteItem: *mut c_void,
    pub DeleteAllItems: *mut c_void,
    pub SetUINT32: *mut c_void,
    pub SetUINT64: *mut c_void,
    pub SetDouble: *mut c_void,
    pub SetGUID: *mut c_void,
    pub SetString: *mut c_void,
    pub SetBlob: *mut c_void,
    pub SetUnknown: *mut c_void,
    pub LockStore: *mut c_void,
    pub UnlockStore: *mut c_void,
    pub GetCount: *mut c_void,
    pub GetItemByIndex: *mut c_void,
    pub CopyAllItems: *mut c_void,
    pub GetSampleFlags: *mut c_void,
    pub SetSampleFlags: *mut c_void,
    pub GetSampleTime: *mut c_void,
    pub SetSampleTime: unsafe extern "system" fn(*mut IMFSample, i64) -> i32,
    pub GetSampleDuration: *mut c_void,
    pub SetSampleDuration: unsafe extern "system" fn(*mut IMFSample, i64) -> i32,
    pub GetBufferCount: *mut c_void,
    pub GetBufferByIndex: *mut c_void,
    pub ConvertToContiguousBuffer:
        unsafe extern "system" fn(*mut IMFSample, *mut *mut IMFMediaBuffer) -> i32,
    pub AddBuffer: unsafe extern "system" fn(*mut IMFSample, *mut IMFMediaBuffer) -> i32,
    pub RemoveBufferByIndex: *mut c_void,
    pub RemoveAllBuffers: *mut c_void,
    pub GetTotalLength: *mut c_void,
    pub CopyToBuffer: *mut c_void,
}
#[repr(C)]
#[derive(Copy, Clone)]
pub struct IMFSinkWriter {
    pub lpVtbl: *mut IMFSinkWriterVtbl,
}
#[repr(C)]
#[derive(Copy, Clone)]
pub struct IMFSinkWriterVtbl {
    pub QueryInterface: *mut c_void,
    pub AddRef: *mut c_void,
    pub Release: unsafe extern "system" fn(*mut IMFSinkWriter) -> u32,
    pub AddStream:
        unsafe extern "system" fn(*mut IMFSinkWriter, *mut IMFMediaType, *mut u32) -> i32,
    pub SetInputMediaType: unsafe extern "system" fn(
        *mut IMFSinkWriter,
        u32,
        *mut IMFMediaType,
        *mut IMFAttributes,
    ) -> i32,
    pub BeginWriting: unsafe extern "system" fn(*mut IMFSinkWriter) -> i32,
    pub WriteSample: unsafe extern "system" fn(*mut IMFSinkWriter, u32, *mut IMFSample) -> i32,
    pub SendStreamTick: *mut c_void,
    pub PlaceMarker: *mut c_void,
    pub NotifyEndOfSegment: *mut c_void,
    pub Flush: *mut c_void,
    pub Finalize: unsafe extern "system" fn(*mut IMFSinkWriter) -> i32,
    pub GetServiceForStream: *mut c_void,
    pub GetStatistics: *mut c_void,
}
#[repr(C)]
#[derive(Copy, Clone)]
pub struct IMFTransform {
    pub lpVtbl: *mut IMFTransformVtbl,
}
#[repr(C)]
#[derive(Copy, Clone)]
pub struct IMFTransformVtbl {
    pub QueryInterface: *mut c_void,
    pub AddRef: *mut c_void,
    pub Release: *mut c_void,
    pub GetStreamLimits: *mut c_void,
    pub GetStreamCount: *mut c_void,
    pub GetStreamIDs: *mut c_void,
    pub GetInputStreamInfo: *mut c_void,
    pub GetOutputStreamInfo:
        unsafe extern "system" fn(*mut IMFTransform, u32, *mut _MFT_OUTPUT_STREAM_INFO) -> i32,
    pub GetAttributes: *mut c_void,
    pub GetInputStreamAttributes: *mut c_void,
    pub GetOutputStreamAttributes: *mut c_void,
    pub DeleteInputStream: *mut c_void,
    pub AddInputStreams: *mut c_void,
    pub GetInputAvailableType: *mut c_void,
    pub GetOutputAvailableType: *mut c_void,
    pub SetInputType:
        unsafe extern "system" fn(*mut IMFTransform, u32, *mut IMFMediaType, u32) -> i32,
    pub SetOutputType:
        unsafe extern "system" fn(*mut IMFTransform, u32, *mut IMFMediaType, u32) -> i32,
    pub GetInputCurrentType: *mut c_void,
    pub GetOutputCurrentType: *mut c_void,
    pub GetInputStatus: *mut c_void,
    pub GetOutputStatus: *mut c_void,
    pub SetOutputBounds: *mut c_void,
    pub ProcessEvent: *mut c_void,
    pub ProcessMessage: unsafe extern "system" fn(*mut IMFTransform, i32, u64) -> i32,
    pub ProcessInput: unsafe extern "system" fn(*mut IMFTransform, u32, *mut IMFSample, u32) -> i32,
    pub ProcessOutput: unsafe extern "system" fn(
        *mut IMFTransform,
        u32,
        u32,
        *mut _MFT_OUTPUT_DATA_BUFFER,
        *mut u32,
    ) -> i32,
}
#[repr(C)]
#[derive(Copy, Clone)]
pub struct IMalloc {
    pub lpVtbl: *mut IMallocVtbl,
}
#[repr(C)]
#[derive(Copy, Clone)]
pub struct IPropertyBag2 {
    pub lpVtbl: *mut IPropertyBag2Vtbl,
}
#[repr(C)]
#[derive(Copy, Clone)]
pub struct IPropertyBag2Vtbl {
    pub QueryInterface: *mut c_void,
    pub AddRef: *mut c_void,
    pub Release: unsafe extern "system" fn(*mut IPropertyBag2) -> u32,
    pub Read: *mut c_void,
    pub Write: unsafe extern "system" fn(
        *mut IPropertyBag2,
        u32,
        *mut tagPROPBAG2,
        *mut tagVARIANT,
    ) -> i32,
    pub CountProperties: *mut c_void,
    pub GetPropertyInfo: *mut c_void,
    pub LoadObject: *mut c_void,
}
#[repr(C)]
#[derive(Copy, Clone)]
pub struct IStream {
    pub lpVtbl: *mut IStreamVtbl,
}
#[repr(C)]
#[derive(Copy, Clone)]
pub struct IStreamVtbl {
    pub QueryInterface: *mut c_void,
    pub AddRef: *mut c_void,
    pub Release: unsafe extern "system" fn(*mut IStream) -> u32,
    pub Read: *mut c_void,
    pub Write: unsafe extern "system" fn(*mut IStream, *mut c_void, u32, *mut u32) -> i32,
    pub Seek:
        unsafe extern "system" fn(*mut IStream, _LARGE_INTEGER, u32, *mut _ULARGE_INTEGER) -> i32,
    pub SetSize: *mut c_void,
    pub CopyTo: *mut c_void,
    pub Commit: unsafe extern "system" fn(*mut IStream, u32) -> i32,
    pub Revert: *mut c_void,
    pub LockRegion: *mut c_void,
    pub UnlockRegion: *mut c_void,
    pub Stat: unsafe extern "system" fn(*mut IStream, *mut tagSTATSTG, u32) -> i32,
    pub Clone: *mut c_void,
}
#[repr(C)]
#[derive(Copy, Clone)]
pub struct IUnknown {
    pub lpVtbl: *mut IUnknownVtbl,
}
#[repr(C)]
#[derive(Copy, Clone)]
pub struct IUnknownVtbl {
    pub QueryInterface:
        unsafe extern "system" fn(*mut IUnknown, *const _GUID, *mut *mut c_void) -> i32,
    pub AddRef: *mut c_void,
    pub Release: unsafe extern "system" fn(*mut IUnknown) -> u32,
}
#[repr(C)]
#[derive(Copy, Clone)]
pub struct IWICBitmap {
    pub lpVtbl: *mut IWICBitmapVtbl,
}
#[repr(C)]
#[derive(Copy, Clone)]
pub struct IWICBitmapDecoder {
    pub lpVtbl: *mut IWICBitmapDecoderVtbl,
}
#[repr(C)]
#[derive(Copy, Clone)]
pub struct IWICBitmapDecoderVtbl {
    pub QueryInterface: *mut c_void,
    pub AddRef: *mut c_void,
    pub Release: unsafe extern "system" fn(*mut IWICBitmapDecoder) -> u32,
    pub QueryCapability: *mut c_void,
    pub Initialize: *mut c_void,
    pub GetContainerFormat: *mut c_void,
    pub GetDecoderInfo: *mut c_void,
    pub CopyPalette: *mut c_void,
    pub GetMetadataQueryReader: *mut c_void,
    pub GetPreview: *mut c_void,
    pub GetColorContexts: *mut c_void,
    pub GetThumbnail: *mut c_void,
    pub GetFrameCount: *mut c_void,
    pub GetFrame: unsafe extern "system" fn(
        *mut IWICBitmapDecoder,
        u32,
        *mut *mut IWICBitmapFrameDecode,
    ) -> i32,
}
#[repr(C)]
#[derive(Copy, Clone)]
pub struct IWICBitmapEncoder {
    pub lpVtbl: *mut IWICBitmapEncoderVtbl,
}
#[repr(C)]
#[derive(Copy, Clone)]
pub struct IWICBitmapEncoderVtbl {
    pub QueryInterface: *mut c_void,
    pub AddRef: *mut c_void,
    pub Release: unsafe extern "system" fn(*mut IWICBitmapEncoder) -> u32,
    pub Initialize: unsafe extern "system" fn(*mut IWICBitmapEncoder, *mut IStream, i32) -> i32,
    pub GetContainerFormat: *mut c_void,
    pub GetEncoderInfo: *mut c_void,
    pub SetColorContexts: *mut c_void,
    pub SetPalette: *mut c_void,
    pub SetThumbnail: *mut c_void,
    pub SetPreview: *mut c_void,
    pub CreateNewFrame: unsafe extern "system" fn(
        *mut IWICBitmapEncoder,
        *mut *mut IWICBitmapFrameEncode,
        *mut *mut IPropertyBag2,
    ) -> i32,
    pub Commit: unsafe extern "system" fn(*mut IWICBitmapEncoder) -> i32,
    pub GetMetadataQueryWriter: *mut c_void,
}
#[repr(C)]
#[derive(Copy, Clone)]
pub struct IWICBitmapFrameDecode {
    pub lpVtbl: *mut IWICBitmapFrameDecodeVtbl,
}
#[repr(C)]
#[derive(Copy, Clone)]
pub struct IWICBitmapFrameDecodeVtbl {
    pub QueryInterface: *mut c_void,
    pub AddRef: *mut c_void,
    pub Release: unsafe extern "system" fn(*mut IWICBitmapFrameDecode) -> u32,
    pub GetSize: unsafe extern "system" fn(*mut IWICBitmapFrameDecode, *mut u32, *mut u32) -> i32,
    pub GetPixelFormat: *mut c_void,
    pub GetResolution: *mut c_void,
    pub CopyPalette: *mut c_void,
    pub CopyPixels: *mut c_void,
    pub GetMetadataQueryReader: *mut c_void,
    pub GetColorContexts: *mut c_void,
    pub GetThumbnail: *mut c_void,
}
#[repr(C)]
#[derive(Copy, Clone)]
pub struct IWICBitmapFrameEncode {
    pub lpVtbl: *mut IWICBitmapFrameEncodeVtbl,
}
#[repr(C)]
#[derive(Copy, Clone)]
pub struct IWICBitmapFrameEncodeVtbl {
    pub QueryInterface: *mut c_void,
    pub AddRef: *mut c_void,
    pub Release: unsafe extern "system" fn(*mut IWICBitmapFrameEncode) -> u32,
    pub Initialize:
        unsafe extern "system" fn(*mut IWICBitmapFrameEncode, *mut IPropertyBag2) -> i32,
    pub SetSize: unsafe extern "system" fn(*mut IWICBitmapFrameEncode, u32, u32) -> i32,
    pub SetResolution: unsafe extern "system" fn(*mut IWICBitmapFrameEncode, f64, f64) -> i32,
    pub SetPixelFormat: unsafe extern "system" fn(*mut IWICBitmapFrameEncode, *mut _GUID) -> i32,
    pub SetColorContexts: *mut c_void,
    pub SetPalette: *mut c_void,
    pub SetThumbnail: *mut c_void,
    pub WritePixels:
        unsafe extern "system" fn(*mut IWICBitmapFrameEncode, u32, u32, u32, *mut u8) -> i32,
    pub WriteSource: *mut c_void,
    pub Commit: unsafe extern "system" fn(*mut IWICBitmapFrameEncode) -> i32,
    pub GetMetadataQueryWriter: *mut c_void,
}
#[repr(C)]
#[derive(Copy, Clone)]
pub struct IWICBitmapScaler {
    pub lpVtbl: *mut IWICBitmapScalerVtbl,
}
#[repr(C)]
#[derive(Copy, Clone)]
pub struct IWICBitmapScalerVtbl {
    pub QueryInterface: *mut c_void,
    pub AddRef: *mut c_void,
    pub Release: unsafe extern "system" fn(*mut IWICBitmapScaler) -> u32,
    pub GetSize: *mut c_void,
    pub GetPixelFormat: *mut c_void,
    pub GetResolution: *mut c_void,
    pub CopyPalette: *mut c_void,
    pub CopyPixels: *mut c_void,
    pub Initialize: unsafe extern "system" fn(
        *mut IWICBitmapScaler,
        *mut IWICBitmapSource,
        u32,
        u32,
        i32,
    ) -> i32,
}
#[repr(C)]
#[derive(Copy, Clone)]
pub struct IWICBitmapSource {
    pub lpVtbl: *mut IWICBitmapSourceVtbl,
}
#[repr(C)]
#[derive(Copy, Clone)]
pub struct IWICBitmapVtbl {
    pub QueryInterface: *mut c_void,
    pub AddRef: *mut c_void,
    pub Release: unsafe extern "system" fn(*mut IWICBitmap) -> u32,
    pub GetSize: *mut c_void,
    pub GetPixelFormat: *mut c_void,
    pub GetResolution: *mut c_void,
    pub CopyPalette: *mut c_void,
    pub CopyPixels:
        unsafe extern "system" fn(*mut IWICBitmap, *mut WICRect, u32, u32, *mut u8) -> i32,
    pub Lock: *mut c_void,
    pub SetPalette: *mut c_void,
    pub SetResolution: *mut c_void,
}
#[repr(C)]
#[derive(Copy, Clone)]
pub struct IWICFormatConverter {
    pub lpVtbl: *mut IWICFormatConverterVtbl,
}
#[repr(C)]
#[derive(Copy, Clone)]
pub struct IWICFormatConverterVtbl {
    pub QueryInterface: *mut c_void,
    pub AddRef: *mut c_void,
    pub Release: unsafe extern "system" fn(*mut IWICFormatConverter) -> u32,
    pub GetSize: *mut c_void,
    pub GetPixelFormat: *mut c_void,
    pub GetResolution: *mut c_void,
    pub CopyPalette: *mut c_void,
    pub CopyPixels:
        unsafe extern "system" fn(*mut IWICFormatConverter, *mut WICRect, u32, u32, *mut u8) -> i32,
    pub Initialize: unsafe extern "system" fn(
        *mut IWICFormatConverter,
        *mut IWICBitmapSource,
        *const _GUID,
        i32,
        *mut IWICPalette,
        f64,
        i32,
    ) -> i32,
    pub CanConvert: *mut c_void,
}
#[repr(C)]
#[derive(Copy, Clone)]
pub struct IWICImagingFactory {
    pub lpVtbl: *mut IWICImagingFactoryVtbl,
}
#[repr(C)]
#[derive(Copy, Clone)]
pub struct IWICImagingFactoryVtbl {
    pub QueryInterface: *mut c_void,
    pub AddRef: *mut c_void,
    pub Release: unsafe extern "system" fn(*mut IWICImagingFactory) -> u32,
    pub CreateDecoderFromFilename: unsafe extern "system" fn(
        *mut IWICImagingFactory,
        *mut u16,
        *const _GUID,
        u32,
        i32,
        *mut *mut IWICBitmapDecoder,
    ) -> i32,
    pub CreateDecoderFromStream: unsafe extern "system" fn(
        *mut IWICImagingFactory,
        *mut IStream,
        *const _GUID,
        i32,
        *mut *mut IWICBitmapDecoder,
    ) -> i32,
    pub CreateDecoderFromFileHandle: *mut c_void,
    pub CreateComponentInfo: *mut c_void,
    pub CreateDecoder: *mut c_void,
    pub CreateEncoder: unsafe extern "system" fn(
        *mut IWICImagingFactory,
        *const _GUID,
        *const _GUID,
        *mut *mut IWICBitmapEncoder,
    ) -> i32,
    pub CreatePalette: *mut c_void,
    pub CreateFormatConverter:
        unsafe extern "system" fn(*mut IWICImagingFactory, *mut *mut IWICFormatConverter) -> i32,
    pub CreateBitmapScaler:
        unsafe extern "system" fn(*mut IWICImagingFactory, *mut *mut IWICBitmapScaler) -> i32,
    pub CreateBitmapClipper: *mut c_void,
    pub CreateBitmapFlipRotator: *mut c_void,
    pub CreateStream:
        unsafe extern "system" fn(*mut IWICImagingFactory, *mut *mut IWICStream) -> i32,
    pub CreateColorContext: *mut c_void,
    pub CreateColorTransformer: *mut c_void,
    pub CreateBitmap: unsafe extern "system" fn(
        *mut IWICImagingFactory,
        u32,
        u32,
        *const _GUID,
        i32,
        *mut *mut IWICBitmap,
    ) -> i32,
    pub CreateBitmapFromSource: *mut c_void,
    pub CreateBitmapFromSourceRect: *mut c_void,
    pub CreateBitmapFromMemory: *mut c_void,
    pub CreateBitmapFromHBITMAP: *mut c_void,
    pub CreateBitmapFromHICON: *mut c_void,
    pub CreateComponentEnumerator: *mut c_void,
    pub CreateFastMetadataEncoderFromDecoder: *mut c_void,
    pub CreateFastMetadataEncoderFromFrameDecode: *mut c_void,
    pub CreateQueryWriter: *mut c_void,
    pub CreateQueryWriterFromReader: *mut c_void,
}
#[repr(C)]
#[derive(Copy, Clone)]
pub struct IWICPalette {
    pub lpVtbl: *mut IWICPaletteVtbl,
}
#[repr(C)]
#[derive(Copy, Clone)]
pub struct IWICStream {
    pub lpVtbl: *mut IWICStreamVtbl,
}
#[repr(C)]
#[derive(Copy, Clone)]
pub struct IWICStreamVtbl {
    pub QueryInterface: *mut c_void,
    pub AddRef: *mut c_void,
    pub Release: unsafe extern "system" fn(*mut IWICStream) -> u32,
    pub Read: *mut c_void,
    pub Write: *mut c_void,
    pub Seek: *mut c_void,
    pub SetSize: *mut c_void,
    pub CopyTo: *mut c_void,
    pub Commit: *mut c_void,
    pub Revert: *mut c_void,
    pub LockRegion: *mut c_void,
    pub UnlockRegion: *mut c_void,
    pub Stat: *mut c_void,
    pub Clone: *mut c_void,
    pub InitializeFromIStream: *mut c_void,
    pub InitializeFromFilename: *mut c_void,
    pub InitializeFromMemory: unsafe extern "system" fn(*mut IWICStream, *mut u8, u32) -> i32,
    pub InitializeFromIStreamRegion: *mut c_void,
}
#[repr(C)]
#[derive(Copy, Clone)]
pub struct IXmlReader {
    pub lpVtbl: *mut IXmlReaderVtbl,
}
#[repr(C)]
#[derive(Copy, Clone)]
pub struct IXmlReaderVtbl {
    pub QueryInterface: *mut c_void,
    pub AddRef: *mut c_void,
    pub Release: unsafe extern "system" fn(*mut IXmlReader) -> u32,
    pub SetInput: unsafe extern "system" fn(*mut IXmlReader, *mut IUnknown) -> i32,
    pub GetProperty: *mut c_void,
    pub SetProperty: unsafe extern "system" fn(*mut IXmlReader, u32, i64) -> i32,
    pub Read: unsafe extern "system" fn(*mut IXmlReader, *mut i32) -> i32,
    pub GetNodeType: *mut c_void,
    pub MoveToFirstAttribute: unsafe extern "system" fn(*mut IXmlReader) -> i32,
    pub MoveToNextAttribute: unsafe extern "system" fn(*mut IXmlReader) -> i32,
    pub MoveToAttributeByName: *mut c_void,
    pub MoveToElement: unsafe extern "system" fn(*mut IXmlReader) -> i32,
    pub GetQualifiedName: *mut c_void,
    pub GetNamespaceUri: *mut c_void,
    pub GetLocalName: unsafe extern "system" fn(*mut IXmlReader, *mut *mut u16, *mut u32) -> i32,
    pub GetPrefix: *mut c_void,
    pub GetValue: unsafe extern "system" fn(*mut IXmlReader, *mut *mut u16, *mut u32) -> i32,
    pub ReadValueChunk: *mut c_void,
    pub GetBaseUri: *mut c_void,
    pub IsDefault: *mut c_void,
    pub IsEmptyElement: *mut c_void,
    pub GetLineNumber: *mut c_void,
    pub GetLinePosition: *mut c_void,
    pub GetAttributeCount: *mut c_void,
    pub GetDepth: *mut c_void,
    pub IsEOF: *mut c_void,
}
#[repr(C)]
#[derive(Copy, Clone)]
pub struct WICRect {
    pub X: i32,
    pub Y: i32,
    pub Width: i32,
    pub Height: i32,
}
#[repr(C)]
#[derive(Copy, Clone)]
pub struct _BLENDFUNCTION {
    pub BlendOp: u8,
    pub BlendFlags: u8,
    pub SourceConstantAlpha: u8,
    pub AlphaFormat: u8,
}
#[repr(C)]
#[derive(Copy, Clone, Default)]
pub struct _BY_HANDLE_FILE_INFORMATION {
    pub dwFileAttributes: u32,
    pub ftCreationTime: _FILETIME,
    pub ftLastAccessTime: _FILETIME,
    pub ftLastWriteTime: _FILETIME,
    pub dwVolumeSerialNumber: u32,
    pub nFileSizeHigh: u32,
    pub nFileSizeLow: u32,
    pub nNumberOfLinks: u32,
    pub nFileIndexHigh: u32,
    pub nFileIndexLow: u32,
}
#[repr(C)]
#[derive(Copy, Clone)]
pub struct _D3DCOLORVALUE {
    pub r: f32,
    pub g: f32,
    pub b: f32,
    pub a: f32,
}
#[repr(C)]
#[derive(Copy, Clone, Default)]
pub struct _DOCINFOW {
    pub cbSize: i32,
    pub lpszDocName: *mut u16,
    pub lpszOutput: *mut u16,
    pub lpszDatatype: *mut u16,
    pub fwType: u32,
}
#[repr(C)]
#[derive(Copy, Clone, Default)]
pub struct _FILETIME {
    pub dwLowDateTime: u32,
    pub dwHighDateTime: u32,
}
#[repr(C)]
#[derive(Copy, Clone)]
pub struct _FILE_DISPOSITION_INFO {
    pub DeleteFileW: u8,
}
#[repr(C)]
#[derive(Copy, Clone, Default, PartialEq, Eq)]
pub struct _GUID {
    pub Data1: u32,
    pub Data2: u16,
    pub Data3: u16,
    pub Data4: [u8; 8],
}
#[repr(C)]
#[derive(Copy, Clone, Default)]
pub struct _HD_ITEMW {
    pub mask: u32,
    pub cxy: i32,
    pub pszText: *mut u16,
    pub hbm: *mut c_void,
    pub cchTextMax: i32,
    pub fmt: i32,
    pub lParam: i64,
    pub iImage: i32,
    pub iOrder: i32,
    pub type_: u32,
    pub pvFilter: *mut c_void,
    pub state: u32,
}
#[repr(C)]
#[derive(Copy, Clone)]
pub struct _JOBOBJECT_BASIC_LIMIT_INFORMATION {
    pub PerProcessUserTimeLimit: _LARGE_INTEGER,
    pub PerJobUserTimeLimit: _LARGE_INTEGER,
    pub LimitFlags: u32,
    pub MinimumWorkingSetSize: usize,
    pub MaximumWorkingSetSize: usize,
    pub ActiveProcessLimit: u32,
    pub Affinity: u64,
    pub PriorityClass: u32,
    pub SchedulingClass: u32,
}
#[repr(C)]
#[derive(Copy, Clone)]
pub struct _JOBOBJECT_EXTENDED_LIMIT_INFORMATION {
    pub BasicLimitInformation: _JOBOBJECT_BASIC_LIMIT_INFORMATION,
    pub IoInfo: _IO_COUNTERS,
    pub ProcessMemoryLimit: usize,
    pub JobMemoryLimit: usize,
    pub PeakProcessMemoryUsed: usize,
    pub PeakJobMemoryUsed: usize,
}
#[repr(C)]
#[derive(Copy, Clone)]
pub struct _LARGE_INTEGERPart0 {
    pub LowPart: u32,
    pub HighPart: i32,
}
#[repr(C)]
#[derive(Copy, Clone)]
pub struct _LARGE_INTEGERPart1 {
    pub LowPart: u32,
    pub HighPart: i32,
}
#[repr(C)]
#[derive(Copy, Clone)]
pub union _LARGE_INTEGER {
    pub anon: _LARGE_INTEGERPart0,
    pub u: _LARGE_INTEGERPart1,
    pub QuadPart: i64,
}
#[repr(C)]
#[derive(Copy, Clone)]
pub struct _MFT_OUTPUT_DATA_BUFFER {
    pub dwStreamID: u32,
    pub pSample: *mut IMFSample,
    pub dwStatus: u32,
    pub pEvents: *mut IMFCollection,
}
#[repr(C)]
#[derive(Copy, Clone)]
pub struct _MFT_OUTPUT_STREAM_INFO {
    pub dwFlags: u32,
    pub cbSize: u32,
    pub cbAlignment: u32,
}
#[repr(C)]
#[derive(Copy, Clone)]
pub struct _NMTBCUSTOMDRAW {
    pub nmcd: tagNMCUSTOMDRAWINFO,
    pub hbrMonoDither: *mut c_void,
    pub hbrLines: *mut c_void,
    pub hpenLines: *mut c_void,
    pub clrText: u32,
    pub clrMark: u32,
    pub clrTextHighlight: u32,
    pub clrBtnFace: u32,
    pub clrBtnHighlight: u32,
    pub clrHighlightHotTrack: u32,
    pub rcText: tagRECT,
    pub nStringBkMode: i32,
    pub nHLStringBkMode: i32,
    pub iListGap: i32,
}
#[repr(C)]
#[derive(Copy, Clone)]
pub struct _OVERLAPPEDPart0Part0 {
    pub Offset: u32,
    pub OffsetHigh: u32,
}
#[repr(C)]
#[derive(Copy, Clone)]
pub union _OVERLAPPEDPart0 {
    pub anon: _OVERLAPPEDPart0Part0,
    pub Pointer: *mut c_void,
}
#[repr(C)]
#[derive(Copy, Clone)]
pub struct _OVERLAPPED {
    pub Internal: u64,
    pub InternalHigh: u64,
    pub anon: _OVERLAPPEDPart0,
    pub hEvent: *mut c_void,
}
#[repr(C)]
#[derive(Copy, Clone)]
pub struct _POINTL {
    pub x: i32,
    pub y: i32,
}
#[repr(C)]
#[derive(Copy, Clone, Default)]
pub struct _PROCESS_INFORMATION {
    pub hProcess: *mut c_void,
    pub hThread: *mut c_void,
    pub dwProcessId: u32,
    pub dwThreadId: u32,
}
#[repr(C)]
#[derive(Copy, Clone, Default)]
pub struct _RECTL {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}
#[repr(C)]
#[derive(Copy, Clone)]
pub struct _RGNDATAHEADER {
    pub dwSize: u32,
    pub iType: u32,
    pub nCount: u32,
    pub nRgnSize: u32,
    pub rcBound: tagRECT,
}
#[repr(C)]
#[derive(Copy, Clone)]
pub union _RTL_RUN_ONCE {
    pub Ptr: *mut c_void,
}
#[repr(C)]
#[derive(Copy, Clone)]
pub struct _RTL_SRWLOCK {
    pub Ptr: *mut c_void,
}
#[repr(C)]
#[derive(Copy, Clone)]
pub struct _SECURITY_ATTRIBUTES {
    pub nLength: u32,
    pub lpSecurityDescriptor: *mut c_void,
    pub bInheritHandle: i32,
}
#[repr(C)]
#[derive(Copy, Clone, Default)]
pub struct _STARTUPINFOW {
    pub cb: u32,
    pub lpReserved: *mut u16,
    pub lpDesktop: *mut u16,
    pub lpTitle: *mut u16,
    pub dwX: u32,
    pub dwY: u32,
    pub dwXSize: u32,
    pub dwYSize: u32,
    pub dwXCountChars: u32,
    pub dwYCountChars: u32,
    pub dwFillAttribute: u32,
    pub dwFlags: u32,
    pub wShowWindow: u16,
    pub cbReserved2: u16,
    pub lpReserved2: *mut u8,
    pub hStdInput: *mut c_void,
    pub hStdOutput: *mut c_void,
    pub hStdError: *mut c_void,
}
#[repr(C)]
#[derive(Copy, Clone, Default)]
pub struct _SYSTEMTIME {
    pub wYear: u16,
    pub wMonth: u16,
    pub wDayOfWeek: u16,
    pub wDay: u16,
    pub wHour: u16,
    pub wMinute: u16,
    pub wSecond: u16,
    pub wMilliseconds: u16,
}
#[repr(C)]
#[derive(Copy, Clone, Default)]
pub struct _TBBUTTON {
    pub iBitmap: i32,
    pub idCommand: i32,
    pub fsState: u8,
    pub fsStyle: u8,
    pub bReserved: [u8; 6],
    pub dwData: u64,
    pub iString: i64,
}
#[repr(C)]
#[derive(Copy, Clone)]
pub struct _ULARGE_INTEGERPart0 {
    pub LowPart: u32,
    pub HighPart: u32,
}
#[repr(C)]
#[derive(Copy, Clone)]
pub struct _ULARGE_INTEGERPart1 {
    pub LowPart: u32,
    pub HighPart: u32,
}
#[repr(C)]
#[derive(Copy, Clone)]
pub union _ULARGE_INTEGER {
    pub anon: _ULARGE_INTEGERPart0,
    pub u: _ULARGE_INTEGERPart1,
    pub QuadPart: u64,
}
#[repr(C)]
#[derive(Copy, Clone, Default)]
pub struct _WIN32_FILE_ATTRIBUTE_DATA {
    pub dwFileAttributes: u32,
    pub ftCreationTime: _FILETIME,
    pub ftLastAccessTime: _FILETIME,
    pub ftLastWriteTime: _FILETIME,
    pub nFileSizeHigh: u32,
    pub nFileSizeLow: u32,
}
#[repr(C)]
#[derive(Copy, Clone)]
pub struct _WIN32_FIND_DATAW {
    pub dwFileAttributes: u32,
    pub ftCreationTime: _FILETIME,
    pub ftLastAccessTime: _FILETIME,
    pub ftLastWriteTime: _FILETIME,
    pub nFileSizeHigh: u32,
    pub nFileSizeLow: u32,
    pub dwReserved0: u32,
    pub dwReserved1: u32,
    pub cFileName: [u16; 260],
    pub cAlternateFileName: [u16; 14],
}
#[repr(C)]
#[derive(Copy, Clone)]
pub struct __MIDL___MIDL_itf_mfobjects_0000_0009_0003 {
    pub guidMajorType: _GUID,
    pub guidSubtype: _GUID,
}
#[repr(C)]
#[derive(Copy, Clone)]
pub struct _nlsversioninfo {
    pub dwNLSVersionInfoSize: u32,
    pub dwNLSVersion: u32,
    pub dwDefinedVersion: u32,
    pub dwEffectiveId: u32,
    pub guidCustomVersion: _GUID,
}
#[repr(C)]
#[derive(Copy, Clone, Default)]
pub struct tagBITMAP {
    pub bmType: i32,
    pub bmWidth: i32,
    pub bmHeight: i32,
    pub bmWidthBytes: i32,
    pub bmPlanes: u16,
    pub bmBitsPixel: u16,
    pub bmBits: *mut c_void,
}
#[repr(C)]
#[derive(Copy, Clone, Default)]
pub struct tagBITMAPINFO {
    pub bmiHeader: tagBITMAPINFOHEADER,
    pub bmiColors: [tagRGBQUAD; 1],
}
#[repr(C)]
#[derive(Copy, Clone, Default)]
pub struct tagBITMAPINFOHEADER {
    pub biSize: u32,
    pub biWidth: i32,
    pub biHeight: i32,
    pub biPlanes: u16,
    pub biBitCount: u16,
    pub biCompression: u32,
    pub biSizeImage: u32,
    pub biXPelsPerMeter: i32,
    pub biYPelsPerMeter: i32,
    pub biClrUsed: u32,
    pub biClrImportant: u32,
}
#[repr(C)]
#[derive(Copy, Clone, Default)]
pub struct tagCHOOSECOLORW {
    pub lStructSize: u32,
    pub hwndOwner: *mut c_void,
    pub hInstance: *mut c_void,
    pub rgbResult: u32,
    pub lpCustColors: *mut u32,
    pub Flags: u32,
    pub lCustData: i64,
    pub lpfnHook: *mut c_void,
    pub lpTemplateName: *mut u16,
}
#[repr(C)]
#[derive(Copy, Clone, Default)]
pub struct tagCOMBOBOXINFO {
    pub cbSize: u32,
    pub rcItem: tagRECT,
    pub rcButton: tagRECT,
    pub stateButton: u32,
    pub hwndCombo: *mut c_void,
    pub hwndItem: *mut c_void,
    pub hwndList: *mut c_void,
}
#[repr(C)]
#[derive(Copy, Clone)]
pub struct tagCOPYDATASTRUCT {
    pub dwData: u64,
    pub cbData: u32,
    pub lpData: *mut c_void,
}
#[repr(C)]
#[derive(Copy, Clone)]
pub struct tagDRAWITEMSTRUCT {
    pub CtlType: u32,
    pub CtlID: u32,
    pub itemID: u32,
    pub itemAction: u32,
    pub itemState: u32,
    pub hwndItem: *mut c_void,
    pub hDC: *mut c_void,
    pub rcItem: tagRECT,
    pub itemData: u64,
}
#[repr(C)]
#[derive(Copy, Clone)]
pub struct tagEMR {
    pub iType: u32,
    pub nSize: u32,
}
#[repr(C)]
#[derive(Copy, Clone)]
pub struct tagEMRALPHABLEND {
    pub emr: tagEMR,
    pub rclBounds: _RECTL,
    pub xDest: i32,
    pub yDest: i32,
    pub cxDest: i32,
    pub cyDest: i32,
    pub dwRop: u32,
    pub xSrc: i32,
    pub ySrc: i32,
    pub xformSrc: tagXFORM,
    pub crBkColorSrc: u32,
    pub iUsageSrc: u32,
    pub offBmiSrc: u32,
    pub cbBmiSrc: u32,
    pub offBitsSrc: u32,
    pub cbBitsSrc: u32,
    pub cxSrc: i32,
    pub cySrc: i32,
}
#[repr(C)]
#[derive(Copy, Clone)]
pub struct tagEMRBITBLT {
    pub emr: tagEMR,
    pub rclBounds: _RECTL,
    pub xDest: i32,
    pub yDest: i32,
    pub cxDest: i32,
    pub cyDest: i32,
    pub dwRop: u32,
    pub xSrc: i32,
    pub ySrc: i32,
    pub xformSrc: tagXFORM,
    pub crBkColorSrc: u32,
    pub iUsageSrc: u32,
    pub offBmiSrc: u32,
    pub cbBmiSrc: u32,
    pub offBitsSrc: u32,
    pub cbBitsSrc: u32,
}
#[repr(C)]
#[derive(Copy, Clone)]
pub struct tagEMRCREATEBRUSHINDIRECT {
    pub emr: tagEMR,
    pub ihBrush: u32,
    pub lb: tagLOGBRUSH32,
}
#[repr(C)]
#[derive(Copy, Clone)]
pub struct tagEMRCREATEPEN {
    pub emr: tagEMR,
    pub ihPen: u32,
    pub lopn: tagLOGPEN,
}
#[repr(C)]
#[derive(Copy, Clone)]
pub struct tagEMRELLIPSE {
    pub emr: tagEMR,
    pub rclBox: _RECTL,
}
#[repr(C)]
#[derive(Copy, Clone)]
pub struct tagEMREXCLUDECLIPRECT {
    pub emr: tagEMR,
    pub rclClip: _RECTL,
}
#[repr(C)]
#[derive(Copy, Clone)]
pub struct tagEMREXTCREATEFONTINDIRECTW {
    pub emr: tagEMR,
    pub ihFont: u32,
    pub elfw: tagEXTLOGFONTW,
}
#[repr(C)]
#[derive(Copy, Clone)]
pub struct tagEMREXTCREATEPEN {
    pub emr: tagEMR,
    pub ihPen: u32,
    pub offBmi: u32,
    pub cbBmi: u32,
    pub offBits: u32,
    pub cbBits: u32,
    pub elp: tagEXTLOGPEN32,
}
#[repr(C)]
#[derive(Copy, Clone)]
pub struct tagEMREXTSELECTCLIPRGN {
    pub emr: tagEMR,
    pub cbRgnData: u32,
    pub iMode: u32,
    pub RgnData: [u8; 1],
}
#[repr(C)]
#[derive(Copy, Clone)]
pub struct tagEMREXTTEXTOUTA {
    pub emr: tagEMR,
    pub rclBounds: _RECTL,
    pub iGraphicsMode: u32,
    pub exScale: f32,
    pub eyScale: f32,
    pub emrtext: tagEMRTEXT,
}
#[repr(C)]
#[derive(Copy, Clone)]
pub struct tagEMRLINETO {
    pub emr: tagEMR,
    pub ptl: _POINTL,
}
#[repr(C)]
#[derive(Copy, Clone)]
pub struct tagEMRPOLYLINE {
    pub emr: tagEMR,
    pub rclBounds: _RECTL,
    pub cptl: u32,
    pub aptl: [_POINTL; 1],
}
#[repr(C)]
#[derive(Copy, Clone)]
pub struct tagEMRPOLYLINE16 {
    pub emr: tagEMR,
    pub rclBounds: _RECTL,
    pub cpts: u32,
    pub apts: [tagPOINTS; 1],
}
#[repr(C)]
#[derive(Copy, Clone)]
pub struct tagEMRSTRETCHDIBITS {
    pub emr: tagEMR,
    pub rclBounds: _RECTL,
    pub xDest: i32,
    pub yDest: i32,
    pub xSrc: i32,
    pub ySrc: i32,
    pub cxSrc: i32,
    pub cySrc: i32,
    pub offBmiSrc: u32,
    pub cbBmiSrc: u32,
    pub offBitsSrc: u32,
    pub cbBitsSrc: u32,
    pub iUsageSrc: u32,
    pub dwRop: u32,
    pub cxDest: i32,
    pub cyDest: i32,
}
#[repr(C)]
#[derive(Copy, Clone)]
pub struct tagEMRTEXT {
    pub ptlReference: _POINTL,
    pub nChars: u32,
    pub offString: u32,
    pub fOptions: u32,
    pub rcl: _RECTL,
    pub offDx: u32,
}
#[repr(C)]
#[derive(Copy, Clone, Default)]
pub struct tagENHMETAHEADER {
    pub iType: u32,
    pub nSize: u32,
    pub rclBounds: _RECTL,
    pub rclFrame: _RECTL,
    pub dSignature: u32,
    pub nVersion: u32,
    pub nBytes: u32,
    pub nRecords: u32,
    pub nHandles: u16,
    pub sReserved: u16,
    pub nDescription: u32,
    pub offDescription: u32,
    pub nPalEntries: u32,
    pub szlDevice: tagSIZE,
    pub szlMillimeters: tagSIZE,
    pub cbPixelFormat: u32,
    pub offPixelFormat: u32,
    pub bOpenGL: u32,
    pub szlMicrometers: tagSIZE,
}
#[repr(C)]
#[derive(Copy, Clone)]
pub struct tagENHMETARECORD {
    pub iType: u32,
    pub nSize: u32,
    pub dParm: [u32; 1],
}
#[repr(C)]
#[derive(Copy, Clone)]
pub struct tagEXTLOGFONTW {
    pub elfLogFont: tagLOGFONTW,
    pub elfFullName: [u16; 64],
    pub elfStyle: [u16; 32],
    pub elfVersion: u32,
    pub elfStyleSize: u32,
    pub elfMatch: u32,
    pub elfReserved: u32,
    pub elfVendorId: [u8; 4],
    pub elfCulture: u32,
    pub elfPanose: tagPANOSE,
}
#[repr(C)]
#[derive(Copy, Clone)]
pub struct tagEXTLOGPEN32 {
    pub elpPenStyle: u32,
    pub elpWidth: u32,
    pub elpBrushStyle: u32,
    pub elpColor: u32,
    pub elpHatch: u32,
    pub elpNumEntries: u32,
    pub elpStyleEntry: [u32; 1],
}
#[repr(C)]
#[derive(Copy, Clone)]
pub struct tagHANDLETABLE {
    pub objectHandle: [*mut c_void; 1],
}
#[repr(C)]
#[derive(Copy, Clone, Default)]
pub struct tagHIGHCONTRASTW {
    pub cbSize: u32,
    pub dwFlags: u32,
    pub lpszDefaultScheme: *mut u16,
}
#[repr(C)]
#[derive(Copy, Clone)]
pub struct tagINITCOMMONCONTROLSEX {
    pub dwSize: u32,
    pub dwICC: u32,
}
#[repr(C)]
#[derive(Copy, Clone)]
pub struct tagLOGBRUSH {
    pub lbStyle: u32,
    pub lbColor: u32,
    pub lbHatch: u64,
}
#[repr(C)]
#[derive(Copy, Clone)]
pub struct tagLOGBRUSH32 {
    pub lbStyle: u32,
    pub lbColor: u32,
    pub lbHatch: u32,
}
#[repr(C)]
#[derive(Copy, Clone, Default)]
pub struct tagLOGFONTW {
    pub lfHeight: i32,
    pub lfWidth: i32,
    pub lfEscapement: i32,
    pub lfOrientation: i32,
    pub lfWeight: i32,
    pub lfItalic: u8,
    pub lfUnderline: u8,
    pub lfStrikeOut: u8,
    pub lfCharSet: u8,
    pub lfOutPrecision: u8,
    pub lfClipPrecision: u8,
    pub lfQuality: u8,
    pub lfPitchAndFamily: u8,
    pub lfFaceName: [u16; 32],
}
#[repr(C)]
#[derive(Copy, Clone)]
pub struct tagLOGPEN {
    pub lopnStyle: u32,
    pub lopnWidth: tagPOINT,
    pub lopnColor: u32,
}
#[repr(C)]
#[derive(Copy, Clone, Default)]
pub struct tagLVCOLUMNW {
    pub mask: u32,
    pub fmt: i32,
    pub cx: i32,
    pub pszText: *mut u16,
    pub cchTextMax: i32,
    pub iSubItem: i32,
    pub iImage: i32,
    pub iOrder: i32,
    pub cxMin: i32,
    pub cxDefault: i32,
    pub cxIdeal: i32,
}
#[repr(C)]
#[derive(Copy, Clone)]
pub struct tagLVDISPINFOW {
    pub hdr: tagNMHDR,
    pub item: tagLVITEMW,
}
#[repr(C)]
#[derive(Copy, Clone, Default)]
pub struct tagLVFINDINFOW {
    pub flags: u32,
    pub psz: *mut u16,
    pub lParam: i64,
    pub pt: tagPOINT,
    pub vkDirection: u32,
}
#[repr(C)]
#[derive(Copy, Clone, Default)]
pub struct tagLVGROUP {
    pub cbSize: u32,
    pub mask: u32,
    pub pszHeader: *mut u16,
    pub cchHeader: i32,
    pub pszFooter: *mut u16,
    pub cchFooter: i32,
    pub iGroupId: i32,
    pub stateMask: u32,
    pub state: u32,
    pub uAlign: u32,
    pub pszSubtitle: *mut u16,
    pub cchSubtitle: u32,
    pub pszTask: *mut u16,
    pub cchTask: u32,
    pub pszDescriptionTop: *mut u16,
    pub cchDescriptionTop: u32,
    pub pszDescriptionBottom: *mut u16,
    pub cchDescriptionBottom: u32,
    pub iTitleImage: i32,
    pub iExtendedImage: i32,
    pub iFirstItem: i32,
    pub cItems: u32,
    pub pszSubsetTitle: *mut u16,
    pub cchSubsetTitle: u32,
}
#[repr(C)]
#[derive(Copy, Clone, Default)]
pub struct tagLVHITTESTINFO {
    pub pt: tagPOINT,
    pub flags: u32,
    pub iItem: i32,
    pub iSubItem: i32,
    pub iGroup: i32,
}
#[repr(C)]
#[derive(Copy, Clone, Default)]
pub struct tagLVITEMW {
    pub mask: u32,
    pub iItem: i32,
    pub iSubItem: i32,
    pub state: u32,
    pub stateMask: u32,
    pub pszText: *mut u16,
    pub cchTextMax: i32,
    pub iImage: i32,
    pub lParam: i64,
    pub iIndent: i32,
    pub iGroupId: i32,
    pub cColumns: u32,
    pub puColumns: *mut u32,
    pub piColFmt: *mut i32,
    pub iGroup: i32,
}
#[repr(C, packed(1))]
#[derive(Copy, Clone)]
pub struct tagLVKEYDOWN {
    pub hdr: tagNMHDR,
    pub wVKey: u16,
    pub flags: u32,
}
#[repr(C)]
#[derive(Copy, Clone, Default)]
pub struct tagMENUITEMINFOW {
    pub cbSize: u32,
    pub fMask: u32,
    pub fType: u32,
    pub fState: u32,
    pub wID: u32,
    pub hSubMenu: *mut c_void,
    pub hbmpChecked: *mut c_void,
    pub hbmpUnchecked: *mut c_void,
    pub dwItemData: u64,
    pub dwTypeData: *mut u16,
    pub cch: u32,
    pub hbmpItem: *mut c_void,
}
#[repr(C)]
#[derive(Copy, Clone)]
pub struct tagMINMAXINFO {
    pub ptReserved: tagPOINT,
    pub ptMaxSize: tagPOINT,
    pub ptMaxPosition: tagPOINT,
    pub ptMinTrackSize: tagPOINT,
    pub ptMaxTrackSize: tagPOINT,
}
#[repr(C)]
#[derive(Copy, Clone, Default)]
pub struct tagMONITORINFO {
    pub cbSize: u32,
    pub rcMonitor: tagRECT,
    pub rcWork: tagRECT,
    pub dwFlags: u32,
}
#[repr(C)]
#[derive(Copy, Clone, Default)]
pub struct tagMSG {
    pub hwnd: *mut c_void,
    pub message: u32,
    pub wParam: u64,
    pub lParam: i64,
    pub time: u32,
    pub pt: tagPOINT,
}
#[repr(C)]
#[derive(Copy, Clone)]
pub struct tagNMCUSTOMDRAWINFO {
    pub hdr: tagNMHDR,
    pub dwDrawStage: u32,
    pub hdc: *mut c_void,
    pub rc: tagRECT,
    pub dwItemSpec: u64,
    pub uItemState: u32,
    pub lItemlParam: i64,
}
#[repr(C)]
#[derive(Copy, Clone)]
pub struct tagNMDATETIMECHANGE {
    pub nmhdr: tagNMHDR,
    pub dwFlags: u32,
    pub st: _SYSTEMTIME,
}
#[repr(C)]
#[derive(Copy, Clone)]
pub struct tagNMHDR {
    pub hwndFrom: *mut c_void,
    pub idFrom: u64,
    pub code: u32,
}
#[repr(C)]
#[derive(Copy, Clone)]
pub struct tagNMITEMACTIVATE {
    pub hdr: tagNMHDR,
    pub iItem: i32,
    pub iSubItem: i32,
    pub uNewState: u32,
    pub uOldState: u32,
    pub uChanged: u32,
    pub ptAction: tagPOINT,
    pub lParam: i64,
    pub uKeyFlags: u32,
}
#[repr(C)]
#[derive(Copy, Clone)]
pub struct tagNMLISTVIEW {
    pub hdr: tagNMHDR,
    pub iItem: i32,
    pub iSubItem: i32,
    pub uNewState: u32,
    pub uOldState: u32,
    pub uChanged: u32,
    pub ptAction: tagPOINT,
    pub lParam: i64,
}
#[repr(C)]
#[derive(Copy, Clone)]
pub struct tagNMLVCUSTOMDRAW {
    pub nmcd: tagNMCUSTOMDRAWINFO,
    pub clrText: u32,
    pub clrTextBk: u32,
    pub iSubItem: i32,
    pub dwItemType: u32,
    pub clrFace: u32,
    pub iIconEffect: i32,
    pub iIconPhase: i32,
    pub iPartId: i32,
    pub iStateId: i32,
    pub rcText: tagRECT,
    pub uAlign: u32,
}
#[repr(C)]
#[derive(Copy, Clone)]
pub struct tagNMLVGETINFOTIPW {
    pub hdr: tagNMHDR,
    pub dwFlags: u32,
    pub pszText: *mut u16,
    pub cchTextMax: i32,
    pub iItem: i32,
    pub iSubItem: i32,
    pub lParam: i64,
}
#[repr(C)]
#[derive(Copy, Clone)]
pub struct tagNMREBARCHEVRON {
    pub hdr: tagNMHDR,
    pub uBand: u32,
    pub wID: u32,
    pub lParam: i64,
    pub rc: tagRECT,
    pub lParamNM: i64,
}
#[repr(C)]
#[derive(Copy, Clone)]
pub struct tagNMTBGETINFOTIPW {
    pub hdr: tagNMHDR,
    pub pszText: *mut u16,
    pub cchTextMax: i32,
    pub iItem: i32,
    pub lParam: i64,
}
#[repr(C)]
#[derive(Copy, Clone)]
pub struct tagNMTBHOTITEM {
    pub hdr: tagNMHDR,
    pub idOld: i32,
    pub idNew: i32,
    pub dwFlags: u32,
}
#[repr(C)]
#[derive(Copy, Clone)]
pub struct tagNMTOOLBARW {
    pub hdr: tagNMHDR,
    pub iItem: i32,
    pub tbButton: _TBBUTTON,
    pub cchText: i32,
    pub pszText: *mut u16,
    pub rcButton: tagRECT,
}
#[repr(C)]
#[derive(Copy, Clone)]
pub struct tagNMTREEVIEWW {
    pub hdr: tagNMHDR,
    pub action: u32,
    pub itemOld: tagTVITEMW,
    pub itemNew: tagTVITEMW,
    pub ptDrag: tagPOINT,
}
#[repr(C)]
#[derive(Copy, Clone)]
pub struct tagNMTTDISPINFOW {
    pub hdr: tagNMHDR,
    pub lpszText: *mut u16,
    pub szText: [u16; 80],
    pub hinst: *mut c_void,
    pub uFlags: u32,
    pub lParam: i64,
}
#[repr(C)]
#[derive(Copy, Clone)]
pub struct tagNMTVCUSTOMDRAW {
    pub nmcd: tagNMCUSTOMDRAWINFO,
    pub clrText: u32,
    pub clrTextBk: u32,
    pub iLevel: i32,
}
#[repr(C)]
#[derive(Copy, Clone)]
pub struct tagNMTVGETINFOTIPW {
    pub hdr: tagNMHDR,
    pub pszText: *mut u16,
    pub cchTextMax: i32,
    pub hItem: *mut c_void,
    pub lParam: i64,
}
#[repr(C)]
#[derive(Copy, Clone, Default)]
pub struct tagOFNW {
    pub lStructSize: u32,
    pub hwndOwner: *mut c_void,
    pub hInstance: *mut c_void,
    pub lpstrFilter: *mut u16,
    pub lpstrCustomFilter: *mut u16,
    pub nMaxCustFilter: u32,
    pub nFilterIndex: u32,
    pub lpstrFile: *mut u16,
    pub nMaxFile: u32,
    pub lpstrFileTitle: *mut u16,
    pub nMaxFileTitle: u32,
    pub lpstrInitialDir: *mut u16,
    pub lpstrTitle: *mut u16,
    pub Flags: u32,
    pub nFileOffset: u16,
    pub nFileExtension: u16,
    pub lpstrDefExt: *mut u16,
    pub lCustData: i64,
    pub lpfnHook: *mut c_void,
    pub lpTemplateName: *mut u16,
    pub pvReserved: *mut c_void,
    pub dwReserved: u32,
    pub FlagsEx: u32,
}
#[repr(C)]
#[derive(Copy, Clone, Default)]
pub struct tagPAINTSTRUCT {
    pub hdc: *mut c_void,
    pub fErase: i32,
    pub rcPaint: tagRECT,
    pub fRestore: i32,
    pub fIncUpdate: i32,
    pub rgbReserved: [u8; 32],
}
#[repr(C)]
#[derive(Copy, Clone, Default)]
pub struct tagPDW {
    pub lStructSize: u32,
    pub hwndOwner: *mut c_void,
    pub hDevMode: *mut c_void,
    pub hDevNames: *mut c_void,
    pub hDC: *mut c_void,
    pub Flags: u32,
    pub nFromPage: u16,
    pub nToPage: u16,
    pub nMinPage: u16,
    pub nMaxPage: u16,
    pub nCopies: u16,
    pub hInstance: *mut c_void,
    pub lCustData: i64,
    pub lpfnPrintHook: *mut c_void,
    pub lpfnSetupHook: *mut c_void,
    pub lpPrintTemplateName: *mut u16,
    pub lpSetupTemplateName: *mut u16,
    pub hPrintTemplate: *mut c_void,
    pub hSetupTemplate: *mut c_void,
}
#[repr(C)]
#[derive(Copy, Clone, Default)]
pub struct tagPIXELFORMATDESCRIPTOR {
    pub nSize: u16,
    pub nVersion: u16,
    pub dwFlags: u32,
    pub iPixelType: u8,
    pub cColorBits: u8,
    pub cRedBits: u8,
    pub cRedShift: u8,
    pub cGreenBits: u8,
    pub cGreenShift: u8,
    pub cBlueBits: u8,
    pub cBlueShift: u8,
    pub cAlphaBits: u8,
    pub cAlphaShift: u8,
    pub cAccumBits: u8,
    pub cAccumRedBits: u8,
    pub cAccumGreenBits: u8,
    pub cAccumBlueBits: u8,
    pub cAccumAlphaBits: u8,
    pub cDepthBits: u8,
    pub cStencilBits: u8,
    pub cAuxBuffers: u8,
    pub iLayerType: u8,
    pub bReserved: u8,
    pub dwLayerMask: u32,
    pub dwVisibleMask: u32,
    pub dwDamageMask: u32,
}
#[repr(C)]
#[derive(Copy, Clone, Default)]
pub struct tagPOINT {
    pub x: i32,
    pub y: i32,
}
#[repr(C)]
#[derive(Copy, Clone)]
pub struct tagPOINTS {
    pub x: i16,
    pub y: i16,
}
#[repr(C)]
#[derive(Copy, Clone, Default)]
pub struct tagPROPBAG2 {
    pub dwType: u32,
    pub vt: u16,
    pub cfType: u16,
    pub dwHint: u32,
    pub pstrName: *mut u16,
    pub clsid: _GUID,
}
#[repr(C)]
#[derive(Copy, Clone)]
pub union tagRAWINPUTPart0 {
    pub mouse: tagRAWMOUSE,
    pub keyboard: tagRAWKEYBOARD,
    pub hid: tagRAWHID,
}
#[repr(C)]
#[derive(Copy, Clone)]
pub struct tagRAWINPUT {
    pub header: tagRAWINPUTHEADER,
    pub data: tagRAWINPUTPart0,
}
#[repr(C)]
#[derive(Copy, Clone)]
pub struct tagRAWINPUTDEVICE {
    pub usUsagePage: u16,
    pub usUsage: u16,
    pub dwFlags: u32,
    pub hwndTarget: *mut c_void,
}
#[repr(C)]
#[derive(Copy, Clone)]
pub struct tagRAWINPUTHEADER {
    pub dwType: u32,
    pub dwSize: u32,
    pub hDevice: *mut c_void,
    pub wParam: u64,
}
#[repr(C)]
#[derive(Copy, Clone)]
pub struct tagRAWMOUSEPart0Part0 {
    pub usButtonFlags: u16,
    pub usButtonData: u16,
}
#[repr(C)]
#[derive(Copy, Clone)]
pub union tagRAWMOUSEPart0 {
    pub ulButtons: u32,
    pub anon: tagRAWMOUSEPart0Part0,
}
#[repr(C)]
#[derive(Copy, Clone)]
pub struct tagRAWMOUSE {
    pub usFlags: u16,
    pub anon: tagRAWMOUSEPart0,
    pub ulRawButtons: u32,
    pub lLastX: i32,
    pub lLastY: i32,
    pub ulExtraInformation: u32,
}
#[repr(C)]
#[derive(Copy, Clone, Default)]
pub struct tagREBARBANDINFOW {
    pub cbSize: u32,
    pub fMask: u32,
    pub fStyle: u32,
    pub clrFore: u32,
    pub clrBack: u32,
    pub lpText: *mut u16,
    pub cch: u32,
    pub iImage: i32,
    pub hwndChild: *mut c_void,
    pub cxMinChild: u32,
    pub cyMinChild: u32,
    pub cx: u32,
    pub hbmBack: *mut c_void,
    pub wID: u32,
    pub cyChild: u32,
    pub cyMaxChild: u32,
    pub cyIntegral: u32,
    pub cxIdeal: u32,
    pub lParam: i64,
    pub cxHeader: u32,
    pub rcChevronLocation: tagRECT,
    pub uChevronState: u32,
}
#[repr(C)]
#[derive(Copy, Clone, Default)]
pub struct tagRECT {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}
#[repr(C)]
#[derive(Copy, Clone, Default)]
pub struct tagSCROLLINFO {
    pub cbSize: u32,
    pub fMask: u32,
    pub nMin: i32,
    pub nMax: i32,
    pub nPage: u32,
    pub nPos: i32,
    pub nTrackPos: i32,
}
#[repr(C)]
#[derive(Copy, Clone, Default)]
pub struct tagSIZE {
    pub cx: i32,
    pub cy: i32,
}
#[repr(C)]
#[derive(Copy, Clone)]
pub struct tagSTATSTG {
    pub pwcsName: *mut u16,
    pub type_: u32,
    pub cbSize: _ULARGE_INTEGER,
    pub mtime: _FILETIME,
    pub ctime: _FILETIME,
    pub atime: _FILETIME,
    pub grfMode: u32,
    pub grfLocksSupported: u32,
    pub clsid: _GUID,
    pub grfStateBits: u32,
    pub reserved: u32,
}
#[repr(C)]
#[derive(Copy, Clone, Default)]
pub struct tagTCHITTESTINFO {
    pub pt: tagPOINT,
    pub flags: u32,
}
#[repr(C)]
#[derive(Copy, Clone, Default)]
pub struct tagTCITEMW {
    pub mask: u32,
    pub dwState: u32,
    pub dwStateMask: u32,
    pub pszText: *mut u16,
    pub cchTextMax: i32,
    pub iImage: i32,
    pub lParam: i64,
}
#[repr(C)]
#[derive(Copy, Clone, Default)]
pub struct tagTEXTMETRICW {
    pub tmHeight: i32,
    pub tmAscent: i32,
    pub tmDescent: i32,
    pub tmInternalLeading: i32,
    pub tmExternalLeading: i32,
    pub tmAveCharWidth: i32,
    pub tmMaxCharWidth: i32,
    pub tmWeight: i32,
    pub tmOverhang: i32,
    pub tmDigitizedAspectX: i32,
    pub tmDigitizedAspectY: i32,
    pub tmFirstChar: u16,
    pub tmLastChar: u16,
    pub tmDefaultChar: u16,
    pub tmBreakChar: u16,
    pub tmItalic: u8,
    pub tmUnderlined: u8,
    pub tmStruckOut: u8,
    pub tmPitchAndFamily: u8,
    pub tmCharSet: u8,
}
#[repr(C)]
#[derive(Copy, Clone, Default)]
pub struct tagTOOLINFOW {
    pub cbSize: u32,
    pub uFlags: u32,
    pub hwnd: *mut c_void,
    pub uId: u64,
    pub rect: tagRECT,
    pub hinst: *mut c_void,
    pub lpszText: *mut u16,
    pub lParam: i64,
    pub lpReserved: *mut c_void,
}
#[repr(C)]
#[derive(Copy, Clone)]
pub struct tagTRACKMOUSEEVENT {
    pub cbSize: u32,
    pub dwFlags: u32,
    pub hwndTrack: *mut c_void,
    pub dwHoverTime: u32,
}
#[repr(C)]
#[derive(Copy, Clone)]
pub struct tagTVDISPINFOW {
    pub hdr: tagNMHDR,
    pub item: tagTVITEMW,
}
#[repr(C)]
#[derive(Copy, Clone, Default)]
pub struct tagTVHITTESTINFO {
    pub pt: tagPOINT,
    pub flags: u32,
    pub hItem: *mut c_void,
}
#[repr(C)]
#[derive(Copy, Clone)]
pub union tagTVINSERTSTRUCTWPart0 {
    pub itemex: tagTVITEMEXW,
    pub item: tagTVITEMW,
}
#[repr(C)]
#[derive(Copy, Clone)]
pub struct tagTVINSERTSTRUCTW {
    pub hParent: *mut c_void,
    pub hInsertAfter: *mut c_void,
    pub anon: tagTVINSERTSTRUCTWPart0,
}
#[repr(C)]
#[derive(Copy, Clone, Default)]
pub struct tagTVITEMW {
    pub mask: u32,
    pub hItem: *mut c_void,
    pub state: u32,
    pub stateMask: u32,
    pub pszText: *mut u16,
    pub cchTextMax: i32,
    pub iImage: i32,
    pub iSelectedImage: i32,
    pub cChildren: i32,
    pub lParam: i64,
}
#[repr(C)]
#[derive(Copy, Clone)]
pub struct tagTVSORTCB {
    pub hParent: *mut c_void,
    pub lpfnCompare: Option<unsafe extern "C" fn(i64, i64, i64) -> i32>,
    pub lParam: i64,
}
#[repr(C)]
#[derive(Copy, Clone)]
pub struct tagVARIANTPart0Part0Part0Part0 {
    pub pvRecord: *mut c_void,
    pub pRecInfo: *mut IRecordInfo,
}
#[repr(C)]
#[derive(Copy, Clone)]
pub union tagVARIANTPart0Part0Part0 {
    pub llVal: i64,
    pub lVal: i32,
    pub bVal: u8,
    pub iVal: i16,
    pub fltVal: f32,
    pub dblVal: f64,
    pub boolVal: i16,
    pub __OBSOLETE__VARIANT_BOOL: i16,
    pub scode: i32,
    pub cyVal: tagCY,
    pub date: f64,
    pub bstrVal: *mut u16,
    pub punkVal: *mut IUnknown,
    pub pdispVal: *mut IDispatch,
    pub parray: *mut tagSAFEARRAY,
    pub pbVal: *mut u8,
    pub piVal: *mut i16,
    pub plVal: *mut i32,
    pub pllVal: *mut i64,
    pub pfltVal: *mut f32,
    pub pdblVal: *mut f64,
    pub pboolVal: *mut i16,
    pub __OBSOLETE__VARIANT_PBOOL: *mut i16,
    pub pscode: *mut i32,
    pub pcyVal: *mut tagCY,
    pub pdate: *mut f64,
    pub pbstrVal: *mut *mut u16,
    pub ppunkVal: *mut *mut IUnknown,
    pub ppdispVal: *mut *mut IDispatch,
    pub pparray: *mut *mut tagSAFEARRAY,
    pub pvarVal: *mut tagVARIANT,
    pub byref: *mut c_void,
    pub cVal: i8,
    pub uiVal: u16,
    pub ulVal: u32,
    pub ullVal: u64,
    pub intVal: i32,
    pub uintVal: u32,
    pub pdecVal: *mut tagDEC,
    pub pcVal: *mut i8,
    pub puiVal: *mut u16,
    pub pulVal: *mut u32,
    pub pullVal: *mut u64,
    pub pintVal: *mut i32,
    pub puintVal: *mut u32,
    pub anon: tagVARIANTPart0Part0Part0Part0,
}
#[repr(C)]
#[derive(Copy, Clone)]
pub struct tagVARIANTPart0Part0 {
    pub vt: u16,
    pub wReserved1: u16,
    pub wReserved2: u16,
    pub wReserved3: u16,
    pub anon: tagVARIANTPart0Part0Part0,
}
#[repr(C)]
#[derive(Copy, Clone)]
pub union tagVARIANTPart0 {
    pub anon: tagVARIANTPart0Part0,
    pub decVal: tagDEC,
}
#[repr(C)]
#[derive(Copy, Clone)]
pub struct tagVARIANT {
    pub anon: tagVARIANTPart0,
}
#[repr(C)]
#[derive(Copy, Clone, Default)]
pub struct tagWINDOWPLACEMENT {
    pub length: u32,
    pub flags: u32,
    pub showCmd: u32,
    pub ptMinPosition: tagPOINT,
    pub ptMaxPosition: tagPOINT,
    pub rcNormalPosition: tagRECT,
}
#[repr(C)]
#[derive(Copy, Clone, Default)]
pub struct tagWNDCLASSW {
    pub style: u32,
    pub lpfnWndProc: Option<DialogProc>,
    pub cbClsExtra: i32,
    pub cbWndExtra: i32,
    pub hInstance: *mut c_void,
    pub hIcon: *mut c_void,
    pub hCursor: *mut c_void,
    pub hbrBackground: *mut c_void,
    pub lpszMenuName: *mut u16,
    pub lpszClassName: *mut u16,
}
#[repr(C)]
#[derive(Copy, Clone)]
pub struct tm {
    pub tm_sec: i32,
    pub tm_min: i32,
    pub tm_hour: i32,
    pub tm_mday: i32,
    pub tm_mon: i32,
    pub tm_year: i32,
    pub tm_wday: i32,
    pub tm_yday: i32,
    pub tm_isdst: i32,
}
#[repr(C)]
#[derive(Copy, Clone)]
pub struct IDispatch {
    pub lpVtbl: *mut IDispatchVtbl,
}
#[repr(C)]
#[derive(Copy, Clone)]
pub struct IMFAttributesVtbl {
    pub QueryInterface: *mut c_void,
    pub AddRef: *mut c_void,
    pub Release: *mut c_void,
    pub GetItem: *mut c_void,
    pub GetItemType: *mut c_void,
    pub CompareItem: *mut c_void,
    pub Compare: *mut c_void,
    pub GetUINT32: *mut c_void,
    pub GetUINT64: *mut c_void,
    pub GetDouble: *mut c_void,
    pub GetGUID: *mut c_void,
    pub GetStringLength: *mut c_void,
    pub GetString: *mut c_void,
    pub GetAllocatedString: *mut c_void,
    pub GetBlobSize: *mut c_void,
    pub GetBlob: *mut c_void,
    pub GetAllocatedBlob: *mut c_void,
    pub GetUnknown: *mut c_void,
    pub SetItem: *mut c_void,
    pub DeleteItem: *mut c_void,
    pub DeleteAllItems: *mut c_void,
    pub SetUINT32: *mut c_void,
    pub SetUINT64: *mut c_void,
    pub SetDouble: *mut c_void,
    pub SetGUID: *mut c_void,
    pub SetString: *mut c_void,
    pub SetBlob: *mut c_void,
    pub SetUnknown: *mut c_void,
    pub LockStore: *mut c_void,
    pub UnlockStore: *mut c_void,
    pub GetCount: *mut c_void,
    pub GetItemByIndex: *mut c_void,
    pub CopyAllItems: *mut c_void,
}
#[repr(C)]
#[derive(Copy, Clone)]
pub struct IMallocVtbl {
    pub QueryInterface: *mut c_void,
    pub AddRef: *mut c_void,
    pub Release: *mut c_void,
    pub Alloc: *mut c_void,
    pub Realloc: *mut c_void,
    pub Free: *mut c_void,
    pub GetSize: *mut c_void,
    pub DidAlloc: *mut c_void,
    pub HeapMinimize: *mut c_void,
}
#[repr(C)]
#[derive(Copy, Clone)]
pub struct IRecordInfo {
    pub lpVtbl: *mut IRecordInfoVtbl,
}
#[repr(C)]
#[derive(Copy, Clone)]
pub struct IWICBitmapSourceVtbl {
    pub QueryInterface: *mut c_void,
    pub AddRef: *mut c_void,
    pub Release: *mut c_void,
    pub GetSize: *mut c_void,
    pub GetPixelFormat: *mut c_void,
    pub GetResolution: *mut c_void,
    pub CopyPalette: *mut c_void,
    pub CopyPixels: *mut c_void,
}
#[repr(C)]
#[derive(Copy, Clone)]
pub struct IWICPaletteVtbl {
    pub QueryInterface: *mut c_void,
    pub AddRef: *mut c_void,
    pub Release: *mut c_void,
    pub InitializePredefined: *mut c_void,
    pub InitializeCustom: *mut c_void,
    pub InitializeFromBitmap: *mut c_void,
    pub InitializeFromPalette: *mut c_void,
    pub GetType: *mut c_void,
    pub GetColorCount: *mut c_void,
    pub GetColors: *mut c_void,
    pub IsBlackWhite: *mut c_void,
    pub IsGrayscale: *mut c_void,
    pub HasAlpha: *mut c_void,
}
#[repr(C)]
#[derive(Copy, Clone)]
pub struct _IO_COUNTERS {
    pub ReadOperationCount: u64,
    pub WriteOperationCount: u64,
    pub OtherOperationCount: u64,
    pub ReadTransferCount: u64,
    pub WriteTransferCount: u64,
    pub OtherTransferCount: u64,
}
#[repr(C)]
#[derive(Copy, Clone)]
pub struct tagCYPart0 {
    pub Lo: u32,
    pub Hi: i32,
}
#[repr(C)]
#[derive(Copy, Clone)]
pub union tagCY {
    pub anon: tagCYPart0,
    pub int64: i64,
}
#[repr(C)]
#[derive(Copy, Clone)]
pub struct tagDECPart0Part0 {
    pub scale: u8,
    pub sign: u8,
}
#[repr(C)]
#[derive(Copy, Clone)]
pub union tagDECPart0 {
    pub anon: tagDECPart0Part0,
    pub signscale: u16,
}
#[repr(C)]
#[derive(Copy, Clone)]
pub struct tagDECPart1Part0 {
    pub Lo32: u32,
    pub Mid32: u32,
}
#[repr(C)]
#[derive(Copy, Clone)]
pub union tagDECPart1 {
    pub anon: tagDECPart1Part0,
    pub Lo64: u64,
}
#[repr(C)]
#[derive(Copy, Clone)]
pub struct tagDEC {
    pub wReserved: u16,
    pub anon: tagDECPart0,
    pub Hi32: u32,
    pub second: tagDECPart1,
}
#[repr(C)]
#[derive(Copy, Clone)]
pub struct tagPANOSE {
    pub bFamilyType: u8,
    pub bSerifStyle: u8,
    pub bWeight: u8,
    pub bProportion: u8,
    pub bContrast: u8,
    pub bStrokeVariation: u8,
    pub bArmStyle: u8,
    pub bLetterform: u8,
    pub bMidline: u8,
    pub bXHeight: u8,
}
#[repr(C)]
#[derive(Copy, Clone)]
pub struct tagRAWHID {
    pub dwSizeHid: u32,
    pub dwCount: u32,
    pub bRawData: [u8; 1],
}
#[repr(C)]
#[derive(Copy, Clone)]
pub struct tagRAWKEYBOARD {
    pub MakeCode: u16,
    pub Flags: u16,
    pub Reserved: u16,
    pub VKey: u16,
    pub Message: u32,
    pub ExtraInformation: u32,
}
#[repr(C)]
#[derive(Copy, Clone, Default)]
pub struct tagRGBQUAD {
    pub rgbBlue: u8,
    pub rgbGreen: u8,
    pub rgbRed: u8,
    pub rgbReserved: u8,
}
#[repr(C)]
#[derive(Copy, Clone)]
pub struct tagSAFEARRAY {
    pub cDims: u16,
    pub fFeatures: u16,
    pub cbElements: u32,
    pub cLocks: u32,
    pub pvData: *mut c_void,
    pub rgsabound: [tagSAFEARRAYBOUND; 1],
}
#[repr(C)]
#[derive(Copy, Clone)]
pub struct tagTVITEMEXW {
    pub mask: u32,
    pub hItem: *mut c_void,
    pub state: u32,
    pub stateMask: u32,
    pub pszText: *mut u16,
    pub cchTextMax: i32,
    pub iImage: i32,
    pub iSelectedImage: i32,
    pub cChildren: i32,
    pub lParam: i64,
    pub iIntegral: i32,
    pub uStateEx: u32,
    pub hwnd: *mut c_void,
    pub iExpandedImage: i32,
    pub iReserved: i32,
}
#[repr(C)]
#[derive(Copy, Clone)]
pub struct tagXFORM {
    pub eM11: f32,
    pub eM12: f32,
    pub eM21: f32,
    pub eM22: f32,
    pub eDx: f32,
    pub eDy: f32,
}
#[repr(C)]
#[derive(Copy, Clone)]
pub struct IDispatchVtbl {
    pub QueryInterface: *mut c_void,
    pub AddRef: *mut c_void,
    pub Release: *mut c_void,
    pub GetTypeInfoCount: *mut c_void,
    pub GetTypeInfo: *mut c_void,
    pub GetIDsOfNames: *mut c_void,
    pub Invoke: *mut c_void,
}
#[repr(C)]
#[derive(Copy, Clone)]
pub struct IRecordInfoVtbl {
    pub QueryInterface: *mut c_void,
    pub AddRef: *mut c_void,
    pub Release: *mut c_void,
    pub RecordInit: *mut c_void,
    pub RecordClear: *mut c_void,
    pub RecordCopy: *mut c_void,
    pub GetGuid: *mut c_void,
    pub GetName: *mut c_void,
    pub GetSize: *mut c_void,
    pub GetTypeInfo: *mut c_void,
    pub GetField: *mut c_void,
    pub GetFieldNoCopy: *mut c_void,
    pub PutField: *mut c_void,
    pub PutFieldNoCopy: *mut c_void,
    pub GetFieldNames: *mut c_void,
    pub IsMatchingType: *mut c_void,
    pub RecordCreate: *mut c_void,
    pub RecordCreateCopy: *mut c_void,
    pub RecordDestroy: *mut c_void,
}
#[repr(C)]
#[derive(Copy, Clone)]
pub struct tagSAFEARRAYBOUND {
    pub cElements: u32,
    pub lLbound: i32,
}
pub const CLSCTX_INPROC_SERVER: i32 = 1;
pub const COINIT_APARTMENTTHREADED: i32 = 2;
pub const COINIT_MULTITHREADED: i32 = 0;
pub const D2D1_ALPHA_MODE_PREMULTIPLIED: i32 = 1;
pub const D2D1_FACTORY_TYPE_SINGLE_THREADED: i32 = 0;
pub const DXGI_FORMAT_B8G8R8A8_UNORM: i32 = 87;
pub const DtdProcessing_Prohibit: i32 = 0;
pub const FileDispositionInfo: i32 = 4;
pub const GetFileExInfoStandard: i32 = 0;
pub const JobObjectExtendedLimitInformation: i32 = 9;
pub const MFT_ENUM_FLAG_SORTANDFILTER: i32 = 64;
pub const MFT_ENUM_FLAG_SYNCMFT: i32 = 1;
pub const MFT_MESSAGE_COMMAND_DRAIN: i32 = 1;
pub const MFT_MESSAGE_COMMAND_FLUSH: i32 = 0;
pub const MFT_MESSAGE_NOTIFY_BEGIN_STREAMING: i32 = 268435456;
pub const MFT_MESSAGE_NOTIFY_END_OF_STREAM: i32 = 268435458;
pub const MFT_MESSAGE_NOTIFY_END_STREAMING: i32 = 268435457;
pub const MFT_MESSAGE_NOTIFY_START_OF_STREAM: i32 = 268435459;
pub const MFT_OUTPUT_STREAM_CAN_PROVIDE_SAMPLES: i32 = 512;
pub const MFT_OUTPUT_STREAM_PROVIDES_SAMPLES: i32 = 256;
pub const MFVideoInterlace_Progressive: i32 = 2;
pub const MF_ACCESSMODE_READWRITE: i32 = 3;
pub const MF_FILEFLAGS_NONE: i32 = 0;
pub const MF_OPENMODE_FAIL_IF_EXIST: i32 = 1;
pub const SHGFP_TYPE_CURRENT: i32 = 0;
pub const STATFLAG_NONAME: i32 = 1;
pub const STGC_DEFAULT: i32 = 0;
pub const STREAM_SEEK_SET: i32 = 0;
pub const VT_R4: i32 = 4;
pub const WICBitmapCacheOnLoad: i32 = 2;
pub const WICBitmapDitherTypeNone: i32 = 0;
pub const WICBitmapEncoderNoCache: i32 = 2;
pub const WICBitmapInterpolationModeFant: i32 = 3;
pub const WICBitmapPaletteTypeCustom: i32 = 0;
pub const WICDecodeMetadataCacheOnDemand: i32 = 0;
pub const XmlNodeType_DocumentType: i32 = 10;
pub const XmlNodeType_Element: i32 = 1;
pub const XmlNodeType_ProcessingInstruction: i32 = 7;
pub const XmlReaderProperty_DtdProcessing: i32 = 4;
pub const XmlReaderProperty_MaxElementDepth: i32 = 6;
pub const XmlReaderProperty_XmlResolver: i32 = 3;
// The safe declarations in this block take only scalar inputs, have no
// lifetime or initialization preconditions, and do not invoke client code.
unsafe extern "C" {
    pub fn AbortDoc(a0: *mut c_void) -> i32;
    pub fn AbortPath(a0: *mut c_void) -> i32;
    pub fn AcquireSRWLockExclusive(a0: *mut _RTL_SRWLOCK);
    pub fn AcquireSRWLockShared(a0: *mut _RTL_SRWLOCK);
    pub fn AdjustWindowRectExForDpi(a0: *mut tagRECT, a1: u32, a2: i32, a3: u32, a4: u32) -> i32;
    pub fn AlphaBlend(
        a0: *mut c_void,
        a1: i32,
        a2: i32,
        a3: i32,
        a4: i32,
        a5: *mut c_void,
        a6: i32,
        a7: i32,
        a8: i32,
        a9: i32,
        a10: _BLENDFUNCTION,
    ) -> i32;
    pub fn AppendMenuW(a0: *mut c_void, a1: u32, a2: u64, a3: *mut u16) -> i32;
    pub fn AssignProcessToJobObject(a0: *mut c_void, a1: *mut c_void) -> i32;
    pub fn BeginPaint(a0: *mut c_void, a1: *mut tagPAINTSTRUCT) -> *mut c_void;
    pub fn BeginPath(a0: *mut c_void) -> i32;
    pub fn BitBlt(
        a0: *mut c_void,
        a1: i32,
        a2: i32,
        a3: i32,
        a4: i32,
        a5: *mut c_void,
        a6: i32,
        a7: i32,
        a8: u32,
    ) -> i32;
    pub fn CharLowerBuffA(a0: *mut i8, a1: u32) -> u32;
    pub fn CharLowerBuffW(a0: *mut u16, a1: u32) -> u32;
    pub fn CharUpperBuffW(a0: *mut u16, a1: u32) -> u32;
    pub fn CheckDlgButton(a0: *mut c_void, a1: i32, a2: u32) -> i32;
    pub fn CheckMenuItem(a0: *mut c_void, a1: u32, a2: u32) -> u32;
    pub fn CheckRadioButton(a0: *mut c_void, a1: i32, a2: i32, a3: i32) -> i32;
    pub fn ChooseColorW(a0: *mut tagCHOOSECOLORW) -> i32;
    pub fn ChoosePixelFormat(a0: *mut c_void, a1: *mut tagPIXELFORMATDESCRIPTOR) -> i32;
    pub fn ClientToScreen(a0: *mut c_void, a1: *mut tagPOINT) -> i32;
    pub fn CloseClipboard() -> i32;
    pub fn CloseEnhMetaFile(a0: *mut c_void) -> *mut c_void;
    pub fn CloseHandle(a0: *mut c_void) -> i32;
    pub fn CloseThemeData(a0: *mut c_void) -> i32;
    pub fn CoCreateGuid(a0: *mut _GUID) -> i32;
    pub fn CoCreateInstance(
        a0: *const _GUID,
        a1: *mut IUnknown,
        a2: u32,
        a3: *const _GUID,
        a4: *mut *mut c_void,
    ) -> i32;
    pub fn CoInitializeEx(a0: *mut c_void, a1: u32) -> i32;
    pub fn CoTaskMemFree(a0: *mut c_void);
    pub fn CoUninitialize();
    pub safe fn CommDlgExtendedError() -> u32;
    pub fn CommandLineToArgvW(a0: *mut u16, a1: *mut i32) -> *mut *mut u16;
    pub fn CompareStringEx(
        a0: *mut u16,
        a1: u32,
        a2: *mut u16,
        a3: i32,
        a4: *mut u16,
        a5: i32,
        a6: *mut _nlsversioninfo,
        a7: *mut c_void,
        a8: i64,
    ) -> i32;
    pub fn CompareStringOrdinal(a0: *mut u16, a1: i32, a2: *mut u16, a3: i32, a4: i32) -> i32;
    pub fn CopyFileW(a0: *mut u16, a1: *mut u16, a2: i32) -> i32;
    pub fn CreateCompatibleBitmap(a0: *mut c_void, a1: i32, a2: i32) -> *mut c_void;
    pub fn CreateCompatibleDC(a0: *mut c_void) -> *mut c_void;
    pub fn CreateDIBSection(
        a0: *mut c_void,
        a1: *mut tagBITMAPINFO,
        a2: u32,
        a3: *mut *mut c_void,
        a4: *mut c_void,
        a5: u32,
    ) -> *mut c_void;
    pub fn CreateDialogParamW(
        a0: *mut c_void,
        a1: *mut u16,
        a2: *mut c_void,
        a3: DialogProc,
        a4: i64,
    ) -> *mut c_void;
    pub fn CreateDirectoryW(a0: *mut u16, a1: *mut _SECURITY_ATTRIBUTES) -> i32;
    pub fn CreateEnhMetaFileW(
        a0: *mut c_void,
        a1: *mut u16,
        a2: *mut tagRECT,
        a3: *mut u16,
    ) -> *mut c_void;
    pub fn CreateFileW(
        a0: *mut u16,
        a1: u32,
        a2: u32,
        a3: *mut _SECURITY_ATTRIBUTES,
        a4: u32,
        a5: u32,
        a6: *mut c_void,
    ) -> *mut c_void;
    pub fn CreateFontIndirectW(a0: *mut tagLOGFONTW) -> *mut c_void;
    pub fn CreateFontW(
        a0: i32,
        a1: i32,
        a2: i32,
        a3: i32,
        a4: i32,
        a5: u32,
        a6: u32,
        a7: u32,
        a8: u32,
        a9: u32,
        a10: u32,
        a11: u32,
        a12: u32,
        a13: *mut u16,
    ) -> *mut c_void;
    pub fn CreateHatchBrush(a0: i32, a1: u32) -> *mut c_void;
    pub fn CreateJobObjectW(a0: *mut _SECURITY_ATTRIBUTES, a1: *mut u16) -> *mut c_void;
    pub fn CreateMenu() -> *mut c_void;
    pub fn CreateMutexW(a0: *mut _SECURITY_ATTRIBUTES, a1: i32, a2: *mut u16) -> *mut c_void;
    pub fn CreatePen(a0: i32, a1: i32, a2: u32) -> *mut c_void;
    pub fn CreatePolygonRgn(a0: *mut tagPOINT, a1: i32, a2: i32) -> *mut c_void;
    pub fn CreatePopupMenu() -> *mut c_void;
    pub fn CreateProcessW(
        a0: *mut u16,
        a1: *mut u16,
        a2: *mut _SECURITY_ATTRIBUTES,
        a3: *mut _SECURITY_ATTRIBUTES,
        a4: i32,
        a5: u32,
        a6: *mut c_void,
        a7: *mut u16,
        a8: *mut _STARTUPINFOW,
        a9: *mut _PROCESS_INFORMATION,
    ) -> i32;
    pub fn CreateSolidBrush(a0: u32) -> *mut c_void;
    pub fn CreateStreamOnHGlobal(a0: *mut c_void, a1: i32, a2: *mut *mut IStream) -> i32;
    pub fn CreateWindowExW(
        a0: u32,
        a1: *mut u16,
        a2: *mut u16,
        a3: u32,
        a4: i32,
        a5: i32,
        a6: i32,
        a7: i32,
        a8: *mut c_void,
        a9: *mut c_void,
        a10: *mut c_void,
        a11: *mut c_void,
    ) -> *mut c_void;
    pub fn CreateXmlReader(a0: *const _GUID, a1: *mut *mut c_void, a2: *mut IMalloc) -> i32;
    pub fn CryptAcquireContextW(a0: *mut u64, a1: *mut u16, a2: *mut u16, a3: u32, a4: u32) -> i32;
    pub fn CryptBinaryToStringA(a0: *mut u8, a1: u32, a2: u32, a3: *mut i8, a4: *mut u32) -> i32;
    pub fn CryptCreateHash(a0: u64, a1: u32, a2: u64, a3: u32, a4: *mut u64) -> i32;
    pub fn CryptDestroyHash(a0: u64) -> i32;
    pub fn CryptGetHashParam(a0: u64, a1: u32, a2: *mut u8, a3: *mut u32, a4: u32) -> i32;
    pub fn CryptHashData(a0: u64, a1: *mut u8, a2: u32, a3: u32) -> i32;
    pub fn CryptReleaseContext(a0: u64, a1: u32) -> i32;
    pub fn CryptStringToBinaryA(
        a0: *mut i8,
        a1: u32,
        a2: u32,
        a3: *mut u8,
        a4: *mut u32,
        a5: *mut u32,
        a6: *mut u32,
    ) -> i32;
    pub fn D2D1CreateFactory(
        a0: i32,
        a1: *const _GUID,
        a2: *mut D2D1_FACTORY_OPTIONS,
        a3: *mut *mut c_void,
    ) -> i32;
    pub fn DefSubclassProc(a0: *mut c_void, a1: u32, a2: u64, a3: i64) -> i64;
    pub fn DefWindowProcW(a0: *mut c_void, a1: u32, a2: u64, a3: i64) -> i64;
    pub fn DeleteDC(a0: *mut c_void) -> i32;
    pub fn DeleteEnhMetaFile(a0: *mut c_void) -> i32;
    pub fn DeleteFileW(a0: *mut u16) -> i32;
    pub fn DeleteMenu(a0: *mut c_void, a1: u32, a2: u32) -> i32;
    pub fn DeleteObject(a0: *mut c_void) -> i32;
    pub fn DestroyMenu(a0: *mut c_void) -> i32;
    pub fn DestroyWindow(a0: *mut c_void) -> i32;
    pub fn DialogBoxParamW(
        a0: *mut c_void,
        a1: *mut u16,
        a2: *mut c_void,
        a3: DialogProc,
        a4: i64,
    ) -> i64;
    pub fn DispatchMessageW(a0: *mut tagMSG) -> i64;
    pub fn DragAcceptFiles(a0: *mut c_void, a1: i32);
    pub fn DragFinish(a0: *mut c_void);
    pub fn DragQueryFileW(a0: *mut c_void, a1: u32, a2: *mut u16, a3: u32) -> u32;
    pub fn DrawFocusRect(a0: *mut c_void, a1: *mut tagRECT) -> i32;
    pub fn DrawFrameControl(a0: *mut c_void, a1: *mut tagRECT, a2: u32, a3: u32) -> i32;
    pub fn DrawTextW(a0: *mut c_void, a1: *mut u16, a2: i32, a3: *mut tagRECT, a4: u32) -> i32;
    pub fn DrawThemeBackground(
        a0: *mut c_void,
        a1: *mut c_void,
        a2: i32,
        a3: i32,
        a4: *mut tagRECT,
        a5: *mut tagRECT,
    ) -> i32;
    pub fn DwmSetWindowAttribute(a0: *mut c_void, a1: u32, a2: *mut c_void, a3: u32) -> i32;
    pub fn Ellipse(a0: *mut c_void, a1: i32, a2: i32, a3: i32, a4: i32) -> i32;
    pub fn EmptyClipboard() -> i32;
    pub fn EnableMenuItem(a0: *mut c_void, a1: u32, a2: u32) -> i32;
    pub fn EnableWindow(a0: *mut c_void, a1: i32) -> i32;
    pub fn EndDialog(a0: *mut c_void, a1: i64) -> i32;
    pub fn EndDoc(a0: *mut c_void) -> i32;
    pub fn EndPage(a0: *mut c_void) -> i32;
    pub fn EndPaint(a0: *mut c_void, a1: *mut tagPAINTSTRUCT) -> i32;
    pub fn EndPath(a0: *mut c_void) -> i32;
    pub fn EnumChildWindows(a0: *mut c_void, a1: WindowEnumerator, a2: i64) -> i32;
    pub fn EnumDisplayMonitors(
        a0: *mut c_void,
        a1: *mut tagRECT,
        a2: MonitorEnumerator,
        a3: i64,
    ) -> i32;
    pub fn EnumEnhMetaFile(
        a0: *mut c_void,
        a1: *mut c_void,
        a2: RecordWriter,
        a3: *mut c_void,
        a4: *mut tagRECT,
    ) -> i32;
    pub fn EnumWindows(a0: WindowEnumerator, a1: i64) -> i32;
    pub fn EqualRect(a0: *mut tagRECT, a1: *mut tagRECT) -> i32;
    pub fn ExtCreatePen(
        a0: u32,
        a1: u32,
        a2: *const tagLOGBRUSH,
        a3: u32,
        a4: *const u32,
    ) -> *mut c_void;
    pub fn ExtSelectClipRgn(a0: *mut c_void, a1: *mut c_void, a2: i32) -> i32;
    pub fn ExtTextOutW(
        a0: *mut c_void,
        a1: i32,
        a2: i32,
        a3: u32,
        a4: *mut tagRECT,
        a5: *mut u16,
        a6: u32,
        a7: *mut i32,
    ) -> i32;
    pub fn FileTimeToLocalFileTime(a0: *mut _FILETIME, a1: *mut _FILETIME) -> i32;
    pub fn FileTimeToSystemTime(a0: *mut _FILETIME, a1: *mut _SYSTEMTIME) -> i32;
    pub fn FillRect(a0: *mut c_void, a1: *mut tagRECT, a2: *mut c_void) -> i32;
    pub fn FindClose(a0: *mut c_void) -> i32;
    pub fn FindFirstFileW(a0: *mut u16, a1: *mut _WIN32_FIND_DATAW) -> *mut c_void;
    pub fn FindNLSStringEx(
        a0: *mut u16,
        a1: u32,
        a2: *mut u16,
        a3: i32,
        a4: *mut u16,
        a5: i32,
        a6: *mut i32,
        a7: *mut _nlsversioninfo,
        a8: *mut c_void,
        a9: i64,
    ) -> i32;
    pub fn FindNextFileW(a0: *mut c_void, a1: *mut _WIN32_FIND_DATAW) -> i32;
    pub fn FindResourceW(a0: *mut c_void, a1: *mut u16, a2: *mut u16) -> *mut c_void;
    pub fn FindStringOrdinal(a0: u32, a1: *mut u16, a2: i32, a3: *mut u16, a4: i32, a5: i32)
        -> i32;
    pub fn FrameRect(a0: *mut c_void, a1: *mut tagRECT, a2: *mut c_void) -> i32;
    pub fn FreeLibrary(a0: *mut c_void) -> i32;
    pub fn GdiFlush() -> i32;
    pub safe fn GetActiveProcessorCount(a0: u16) -> u32;
    pub fn GetActiveWindow() -> *mut c_void;
    pub fn GetAncestor(a0: *mut c_void, a1: u32) -> *mut c_void;
    pub fn GetCapture() -> *mut c_void;
    pub fn GetClassNameW(a0: *mut c_void, a1: *mut u16, a2: i32) -> i32;
    pub fn GetClientRect(a0: *mut c_void, a1: *mut tagRECT) -> i32;
    pub fn GetClipBox(a0: *mut c_void, a1: *mut tagRECT) -> i32;
    pub fn GetComboBoxInfo(a0: *mut c_void, a1: *mut tagCOMBOBOXINFO) -> i32;
    pub fn GetCommandLineW() -> *mut u16;
    pub safe fn GetCurrentProcessId() -> u32;
    pub fn GetCursorPos(a0: *mut tagPOINT) -> i32;
    pub fn WindowFromPoint(point: tagPOINT) -> *mut c_void;
    pub fn GetDC(a0: *mut c_void) -> *mut c_void;
    pub fn GetDCEx(a0: *mut c_void, a1: *mut c_void, a2: u32) -> *mut c_void;
    pub fn GetDateFormatEx(
        a0: *mut u16,
        a1: u32,
        a2: *mut _SYSTEMTIME,
        a3: *mut u16,
        a4: *mut u16,
        a5: i32,
        a6: *mut u16,
    ) -> i32;
    pub fn GetDeviceCaps(a0: *mut c_void, a1: i32) -> i32;
    pub fn GetDlgCtrlID(a0: *mut c_void) -> i32;
    pub fn GetDlgItem(a0: *mut c_void, a1: i32) -> *mut c_void;
    pub fn GetDlgItemInt(a0: *mut c_void, a1: i32, a2: *mut i32, a3: i32) -> u32;
    pub fn GetDlgItemTextW(a0: *mut c_void, a1: i32, a2: *mut u16, a3: i32) -> u32;
    pub fn GetDpiForWindow(a0: *mut c_void) -> u32;
    pub fn GetEnhMetaFileHeader(a0: *mut c_void, a1: u32, a2: *mut tagENHMETAHEADER) -> u32;
    pub fn GetEnvironmentVariableW(a0: *mut u16, a1: *mut u16, a2: u32) -> u32;
    pub fn GetFileAttributesExW(a0: *mut u16, a1: i32, a2: *mut c_void) -> i32;
    pub fn GetFileAttributesW(a0: *mut u16) -> u32;
    pub fn GetFileInformationByHandle(a0: *mut c_void, a1: *mut _BY_HANDLE_FILE_INFORMATION)
        -> i32;
    pub fn GetFocus() -> *mut c_void;
    pub fn GetFullPathNameW(a0: *mut u16, a1: u32, a2: *mut u16, a3: *mut *mut u16) -> u32;
    pub fn GetHGlobalFromStream(a0: *mut IStream, a1: *mut *mut c_void) -> i32;
    pub safe fn GetKeyState(a0: i32) -> i16;
    pub fn GetLastActivePopup(a0: *mut c_void) -> *mut c_void;
    pub safe fn GetLastError() -> u32;
    pub fn GetLocalTime(a0: *mut _SYSTEMTIME);
    pub fn GetMenu(a0: *mut c_void) -> *mut c_void;
    pub fn GetMenuItemCount(a0: *mut c_void) -> i32;
    pub fn GetMenuState(a0: *mut c_void, a1: u32, a2: u32) -> u32;
    pub fn GetMessageW(a0: *mut tagMSG, a1: *mut c_void, a2: u32, a3: u32) -> i32;
    pub fn GetModuleFileNameW(a0: *mut c_void, a1: *mut u16, a2: u32) -> u32;
    pub fn GetModuleHandleW(a0: *mut u16) -> *mut c_void;
    pub fn GetMonitorInfoW(a0: *mut c_void, a1: *mut tagMONITORINFO) -> i32;
    pub fn GetNextDlgTabItem(a0: *mut c_void, a1: *mut c_void, a2: i32) -> *mut c_void;
    pub fn GetObjectType(a0: *mut c_void) -> u32;
    pub fn GetObjectW(a0: *mut c_void, a1: i32, a2: *mut c_void) -> i32;
    pub fn GetOpenFileNameW(a0: *mut tagOFNW) -> i32;
    pub fn GetParent(a0: *mut c_void) -> *mut c_void;
    pub fn GetPath(a0: *mut c_void, a1: *mut tagPOINT, a2: *mut u8, a3: i32) -> i32;
    pub fn GetPixelFormat(a0: *mut c_void) -> i32;
    pub fn GetProcAddress(a0: *mut c_void, a1: *mut i8) -> *mut c_void;
    pub fn GetPropW(a0: *mut c_void, a1: *mut u16) -> *mut c_void;
    pub fn GetRawInputData(a0: *mut c_void, a1: u32, a2: *mut c_void, a3: *mut u32, a4: u32)
        -> u32;
    pub fn GetSaveFileNameW(a0: *mut tagOFNW) -> i32;
    pub fn GetScrollInfo(a0: *mut c_void, a1: i32, a2: *mut tagSCROLLINFO) -> i32;
    pub fn GetScrollPos(a0: *mut c_void, a1: i32) -> i32;
    pub fn GetStockObject(a0: i32) -> *mut c_void;
    pub fn GetStringTypeW(a0: u32, a1: *mut u16, a2: i32, a3: *mut u16) -> i32;
    pub safe fn GetSysColor(a0: i32) -> u32;
    pub fn GetSysColorBrush(a0: i32) -> *mut c_void;
    pub safe fn GetSystemMetricsForDpi(a0: i32, a1: u32) -> i32;
    pub fn GetSystemTime(a0: *mut _SYSTEMTIME);
    pub fn GetSystemTimeAsFileTime(a0: *mut _FILETIME);
    pub fn GetTempPathW(a0: u32, a1: *mut u16) -> u32;
    pub fn GetTextExtentExPointW(
        a0: *mut c_void,
        a1: *mut u16,
        a2: i32,
        a3: i32,
        a4: *mut i32,
        a5: *mut i32,
        a6: *mut tagSIZE,
    ) -> i32;
    pub fn GetTextExtentPoint32W(a0: *mut c_void, a1: *mut u16, a2: i32, a3: *mut tagSIZE) -> i32;
    pub fn GetTextExtentPointI(a0: *mut c_void, a1: *mut u16, a2: i32, a3: *mut tagSIZE) -> i32;
    pub fn GetTextMetricsW(a0: *mut c_void, a1: *mut tagTEXTMETRICW) -> i32;
    pub safe fn GetTickCount64() -> u64;
    pub fn GetTimeFormatEx(
        a0: *mut u16,
        a1: u32,
        a2: *mut _SYSTEMTIME,
        a3: *mut u16,
        a4: *mut u16,
        a5: i32,
    ) -> i32;
    pub fn GetWindow(a0: *mut c_void, a1: u32) -> *mut c_void;
    pub fn GetWindowLongPtrW(a0: *mut c_void, a1: i32) -> i64;
    pub fn GetWindowPlacement(a0: *mut c_void, a1: *mut tagWINDOWPLACEMENT) -> i32;
    pub fn GetWindowRect(a0: *mut c_void, a1: *mut tagRECT) -> i32;
    pub fn GetWindowTextLengthW(a0: *mut c_void) -> i32;
    pub fn GetWindowTextW(a0: *mut c_void, a1: *mut u16, a2: i32) -> i32;
    pub fn GetWindowThreadProcessId(a0: *mut c_void, a1: *mut u32) -> u32;
    pub fn GlobalAlloc(a0: u32, a1: usize) -> *mut c_void;
    pub fn GlobalFree(a0: *mut c_void) -> *mut c_void;
    pub fn GlobalLock(a0: *mut c_void) -> *mut c_void;
    pub fn GlobalSize(a0: *mut c_void) -> usize;
    pub fn GlobalUnlock(a0: *mut c_void) -> i32;
    pub fn ImageList_Add(a0: *mut c_void, a1: *mut c_void, a2: *mut c_void) -> i32;
    pub fn ImageList_AddMasked(a0: *mut c_void, a1: *mut c_void, a2: u32) -> i32;
    pub fn ImageList_Create(a0: i32, a1: i32, a2: u32, a3: i32, a4: i32) -> *mut c_void;
    pub fn ImageList_Destroy(a0: *mut c_void) -> i32;
    pub fn ImageList_Draw(
        a0: *mut c_void,
        a1: i32,
        a2: *mut c_void,
        a3: i32,
        a4: i32,
        a5: u32,
    ) -> i32;
    pub fn ImageList_GetImageCount(a0: *mut c_void) -> i32;
    pub fn ImageList_Remove(a0: *mut c_void, a1: i32) -> i32;
    pub fn ImageList_Replace(a0: *mut c_void, a1: i32, a2: *mut c_void, a3: *mut c_void) -> i32;
    pub fn ImageList_SetImageCount(a0: *mut c_void, a1: u32) -> i32;
    pub fn InflateRect(a0: *mut tagRECT, a1: i32, a2: i32) -> i32;
    pub fn InitCommonControlsEx(a0: *mut tagINITCOMMONCONTROLSEX) -> i32;
    pub fn InitOnceExecuteOnce(
        a0: *mut _RTL_RUN_ONCE,
        a1: *mut c_void,
        a2: *mut c_void,
        a3: *mut *mut c_void,
    ) -> i32;
    pub fn InitializeSRWLock(a0: *mut _RTL_SRWLOCK);
    pub fn IntersectClipRect(a0: *mut c_void, a1: i32, a2: i32, a3: i32, a4: i32) -> i32;
    pub fn IntersectRect(a0: *mut tagRECT, a1: *mut tagRECT, a2: *mut tagRECT) -> i32;
    pub fn InvalidateRect(a0: *mut c_void, a1: *mut tagRECT, a2: i32) -> i32;
    pub fn IsChild(a0: *mut c_void, a1: *mut c_void) -> i32;
    pub fn IsDialogMessageW(a0: *mut c_void, a1: *mut tagMSG) -> i32;
    pub fn IsDlgButtonChecked(a0: *mut c_void, a1: i32) -> u32;
    pub fn IsIconic(a0: *mut c_void) -> i32;
    pub fn IsRectEmpty(a0: *mut tagRECT) -> i32;
    pub safe fn IsValidCodePage(a0: u32) -> i32;
    pub fn IsWindow(a0: *mut c_void) -> i32;
    pub fn IsWindowEnabled(a0: *mut c_void) -> i32;
    pub fn IsWindowVisible(a0: *mut c_void) -> i32;
    pub fn IsZoomed(a0: *mut c_void) -> i32;
    pub fn KillTimer(a0: *mut c_void, a1: u64) -> i32;
    pub fn LPtoDP(a0: *mut c_void, a1: *mut tagPOINT, a2: i32) -> i32;
    pub fn LineTo(a0: *mut c_void, a1: i32, a2: i32) -> i32;
    pub fn LoadCursorW(a0: *mut c_void, a1: *mut u16) -> *mut c_void;
    pub fn LoadIconW(a0: *mut c_void, a1: *mut u16) -> *mut c_void;
    pub fn LoadLibraryExW(a0: *mut u16, a1: *mut c_void, a2: u32) -> *mut c_void;
    pub fn LoadResource(a0: *mut c_void, a1: *mut c_void) -> *mut c_void;
    pub fn LocalFree(a0: *mut c_void) -> *mut c_void;
    pub fn LockResource(a0: *mut c_void) -> *mut c_void;
    pub fn MFCreateAlignedMemoryBuffer(a0: u32, a1: u32, a2: *mut *mut IMFMediaBuffer) -> i32;
    pub fn MFCreateFile(
        a0: i32,
        a1: i32,
        a2: i32,
        a3: *mut u16,
        a4: *mut *mut IMFByteStream,
    ) -> i32;
    pub fn MFCreateMediaType(a0: *mut *mut IMFMediaType) -> i32;
    pub fn MFCreateMemoryBuffer(a0: u32, a1: *mut *mut IMFMediaBuffer) -> i32;
    pub fn MFCreateSample(a0: *mut *mut IMFSample) -> i32;
    pub fn MFCreateSinkWriterFromURL(
        a0: *mut u16,
        a1: *mut IMFByteStream,
        a2: *mut IMFAttributes,
        a3: *mut *mut IMFSinkWriter,
    ) -> i32;
    pub fn MFShutdown() -> i32;
    pub fn MFStartup(a0: u32, a1: u32) -> i32;
    pub fn MFTEnumEx(
        a0: _GUID,
        a1: u32,
        a2: *mut __MIDL___MIDL_itf_mfobjects_0000_0009_0003,
        a3: *mut __MIDL___MIDL_itf_mfobjects_0000_0009_0003,
        a4: *mut *mut *mut IMFActivate,
        a5: *mut u32,
    ) -> i32;
    pub fn MapDialogRect(a0: *mut c_void, a1: *mut tagRECT) -> i32;
    pub fn MapWindowPoints(a0: *mut c_void, a1: *mut c_void, a2: *mut tagPOINT, a3: u32) -> i32;
    pub fn MessageBoxW(a0: *mut c_void, a1: *mut u16, a2: *mut u16, a3: u32) -> i32;
    pub fn MonitorFromPoint(a0: tagPOINT, a1: u32) -> *mut c_void;
    pub fn MonitorFromRect(a0: *mut tagRECT, a1: u32) -> *mut c_void;
    pub fn MonitorFromWindow(a0: *mut c_void, a1: u32) -> *mut c_void;
    pub fn MoveFileExW(a0: *mut u16, a1: *mut u16, a2: u32) -> i32;
    pub fn MoveToEx(a0: *mut c_void, a1: i32, a2: i32, a3: *mut tagPOINT) -> i32;
    pub fn MoveWindow(a0: *mut c_void, a1: i32, a2: i32, a3: i32, a4: i32, a5: i32) -> i32;
    pub fn MsgWaitForMultipleObjects(
        a0: u32,
        a1: *mut *mut c_void,
        a2: i32,
        a3: u32,
        a4: u32,
    ) -> u32;
    pub safe fn MulDiv(a0: i32, a1: i32, a2: i32) -> i32;
    pub fn MultiByteToWideChar(
        a0: u32,
        a1: u32,
        a2: *mut i8,
        a3: i32,
        a4: *mut u16,
        a5: i32,
    ) -> i32;
    pub fn OffsetRect(a0: *mut tagRECT, a1: i32, a2: i32) -> i32;
    pub fn OffsetViewportOrgEx(a0: *mut c_void, a1: i32, a2: i32, a3: *mut tagPOINT) -> i32;
    pub fn OffsetWindowOrgEx(a0: *mut c_void, a1: i32, a2: i32, a3: *mut tagPOINT) -> i32;
    pub fn OpenClipboard(a0: *mut c_void) -> i32;
    pub fn OpenProcess(a0: u32, a1: i32, a2: u32) -> *mut c_void;
    pub fn OpenThemeData(a0: *mut c_void, a1: *mut u16) -> *mut c_void;
    pub fn PatBlt(a0: *mut c_void, a1: i32, a2: i32, a3: i32, a4: i32, a5: u32) -> i32;
    pub fn PeekMessageW(a0: *mut tagMSG, a1: *mut c_void, a2: u32, a3: u32, a4: u32) -> i32;
    pub fn PlayEnhMetaFile(a0: *mut c_void, a1: *mut c_void, a2: *mut tagRECT) -> i32;
    pub fn PlayEnhMetaFileRecord(
        a0: *mut c_void,
        a1: *mut tagHANDLETABLE,
        a2: *mut tagENHMETARECORD,
        a3: u32,
    ) -> i32;
    pub fn PolyBezier(a0: *mut c_void, a1: *mut tagPOINT, a2: u32) -> i32;
    pub fn PolyPolyline(a0: *mut c_void, a1: *const tagPOINT, a2: *const u32, a3: u32) -> i32;
    pub fn Polygon(a0: *mut c_void, a1: *const tagPOINT, a2: i32) -> i32;
    pub fn Polyline(a0: *mut c_void, a1: *const tagPOINT, a2: i32) -> i32;
    pub fn PostMessageW(a0: *mut c_void, a1: u32, a2: u64, a3: i64) -> i32;
    pub fn PostQuitMessage(a0: i32);
    pub fn PrintDlgW(a0: *mut tagPDW) -> i32;
    pub fn PtInRect(a0: *mut tagRECT, a1: tagPOINT) -> i32;
    pub fn QueryFullProcessImageNameW(a0: *mut c_void, a1: u32, a2: *mut u16, a3: *mut u32) -> i32;
    pub fn ReadFile(
        a0: *mut c_void,
        a1: *mut c_void,
        a2: u32,
        a3: *mut u32,
        a4: *mut _OVERLAPPED,
    ) -> i32;
    pub fn RectVisible(a0: *mut c_void, a1: *mut tagRECT) -> i32;
    pub fn Rectangle(a0: *mut c_void, a1: i32, a2: i32, a3: i32, a4: i32) -> i32;
    pub fn RedrawWindow(a0: *mut c_void, a1: *mut tagRECT, a2: *mut c_void, a3: u32) -> i32;
    pub fn RegGetValueW(
        a0: *mut c_void,
        a1: *mut u16,
        a2: *mut u16,
        a3: u32,
        a4: *mut u32,
        a5: *mut c_void,
        a6: *mut u32,
    ) -> i32;
    pub fn UnregisterClassW(name: *const u16, instance: *mut c_void) -> i32;
    pub fn RegisterClassW(a0: *mut tagWNDCLASSW) -> u16;
    pub fn RegisterRawInputDevices(a0: *mut tagRAWINPUTDEVICE, a1: u32, a2: u32) -> i32;
    pub fn ReleaseCapture() -> i32;
    pub fn ReleaseDC(a0: *mut c_void, a1: *mut c_void) -> i32;
    pub fn ReleaseMutex(a0: *mut c_void) -> i32;
    pub fn ReleaseSRWLockExclusive(a0: *mut _RTL_SRWLOCK);
    pub fn ReleaseSRWLockShared(a0: *mut _RTL_SRWLOCK);
    pub fn RemoveDirectoryW(a0: *mut u16) -> i32;
    pub fn RemovePropW(a0: *mut c_void, a1: *mut u16) -> *mut c_void;
    pub fn RemoveWindowSubclass(a0: *mut c_void, a1: SubclassProc, a2: u64) -> i32;
    pub fn RestoreDC(a0: *mut c_void, a1: i32) -> i32;
    pub fn ResumeThread(a0: *mut c_void) -> u32;
    pub fn RoundRect(a0: *mut c_void, a1: i32, a2: i32, a3: i32, a4: i32, a5: i32, a6: i32) -> i32;
    pub fn SHCreateMemStream(a0: *mut u8, a1: u32) -> *mut IStream;
    pub fn SHCreateStreamOnFileEx(
        a0: *mut u16,
        a1: u32,
        a2: u32,
        a3: i32,
        a4: *mut IStream,
        a5: *mut *mut IStream,
    ) -> i32;
    pub fn SHGetFolderPathW(
        a0: *mut c_void,
        a1: i32,
        a2: *mut c_void,
        a3: u32,
        a4: *mut u16,
    ) -> i32;
    pub fn SaveDC(a0: *mut c_void) -> i32;
    pub fn ScreenToClient(a0: *mut c_void, a1: *mut tagPOINT) -> i32;
    pub fn SelectObject(a0: *mut c_void, a1: *mut c_void) -> *mut c_void;
    pub fn SendDlgItemMessageW(a0: *mut c_void, a1: i32, a2: u32, a3: u64, a4: i64) -> i64;
    pub fn SendMessageTimeoutW(
        a0: *mut c_void,
        a1: u32,
        a2: u64,
        a3: i64,
        a4: u32,
        a5: u32,
        a6: *mut u64,
    ) -> i64;
    pub fn SendMessageW(a0: *mut c_void, a1: u32, a2: u64, a3: i64) -> i64;
    pub fn SetBkColor(a0: *mut c_void, a1: u32) -> u32;
    pub fn SetBkMode(a0: *mut c_void, a1: i32) -> i32;
    pub fn SetBrushOrgEx(a0: *mut c_void, a1: i32, a2: i32, a3: *mut tagPOINT) -> i32;
    pub fn SetCapture(a0: *mut c_void) -> *mut c_void;
    pub fn SetClipboardData(a0: u32, a1: *mut c_void) -> *mut c_void;
    pub fn GetCursor() -> *mut c_void;
    pub fn SetCursor(a0: *mut c_void) -> *mut c_void;
    pub fn SetDCBrushColor(a0: *mut c_void, a1: u32) -> u32;
    pub fn SetDCPenColor(a0: *mut c_void, a1: u32) -> u32;
    pub fn SetDIBitsToDevice(
        a0: *mut c_void,
        a1: i32,
        a2: i32,
        a3: u32,
        a4: u32,
        a5: i32,
        a6: i32,
        a7: u32,
        a8: u32,
        a9: *const c_void,
        a10: *const tagBITMAPINFO,
        a11: u32,
    ) -> i32;
    pub fn SetDlgItemInt(a0: *mut c_void, a1: i32, a2: u32, a3: i32) -> i32;
    pub fn SetDlgItemTextW(a0: *mut c_void, a1: i32, a2: *mut u16) -> i32;
    pub fn SetFileInformationByHandle(a0: *mut c_void, a1: i32, a2: *mut c_void, a3: u32) -> i32;
    pub fn SetFilePointerEx(
        a0: *mut c_void,
        a1: _LARGE_INTEGER,
        a2: *mut _LARGE_INTEGER,
        a3: u32,
    ) -> i32;
    pub fn SetFocus(a0: *mut c_void) -> *mut c_void;
    pub fn SetForegroundWindow(a0: *mut c_void) -> i32;
    pub fn SetInformationJobObject(a0: *mut c_void, a1: i32, a2: *mut c_void, a3: u32) -> i32;
    pub fn SetMapMode(a0: *mut c_void, a1: i32) -> i32;
    pub fn SetMenu(a0: *mut c_void, a1: *mut c_void) -> i32;
    pub fn SetMenuItemInfoW(a0: *mut c_void, a1: u32, a2: i32, a3: *mut tagMENUITEMINFOW) -> i32;
    pub fn SetPixelFormat(a0: *mut c_void, a1: i32, a2: *mut tagPIXELFORMATDESCRIPTOR) -> i32;
    pub fn SetPixelV(a0: *mut c_void, a1: i32, a2: i32, a3: u32) -> i32;
    pub fn SetProcessDpiAwarenessContext(a0: *mut c_void) -> i32;
    pub fn SetPropW(a0: *mut c_void, a1: *mut u16, a2: *mut c_void) -> i32;
    pub fn SetRectEmpty(a0: *mut tagRECT) -> i32;
    pub fn SetScrollInfo(a0: *mut c_void, a1: i32, a2: *mut tagSCROLLINFO, a3: i32) -> i32;
    pub fn SetScrollPos(a0: *mut c_void, a1: i32, a2: i32, a3: i32) -> i32;
    pub fn SetStretchBltMode(a0: *mut c_void, a1: i32) -> i32;
    pub fn SetTextAlign(a0: *mut c_void, a1: u32) -> u32;
    pub fn SetTextColor(a0: *mut c_void, a1: u32) -> u32;
    pub fn SetTimer(a0: *mut c_void, a1: u64, a2: u32, a3: Option<TimerProc>) -> u64;
    pub fn SetViewportExtEx(a0: *mut c_void, a1: i32, a2: i32, a3: *mut tagSIZE) -> i32;
    pub fn SetViewportOrgEx(a0: *mut c_void, a1: i32, a2: i32, a3: *mut tagPOINT) -> i32;
    pub fn SetWindowExtEx(a0: *mut c_void, a1: i32, a2: i32, a3: *mut tagSIZE) -> i32;
    pub fn SetWindowLongPtrW(a0: *mut c_void, a1: i32, a2: i64) -> i64;
    pub fn SetWindowPos(
        a0: *mut c_void,
        a1: *mut c_void,
        a2: i32,
        a3: i32,
        a4: i32,
        a5: i32,
        a6: u32,
    ) -> i32;
    pub fn GetWindowSubclass(
        h: *mut c_void,
        callback: SubclassProc,
        id: u64,
        data: *mut u64,
    ) -> i32;
    pub fn SetWindowSubclass(a0: *mut c_void, a1: SubclassProc, a2: u64, a3: u64) -> i32;
    pub fn SetWindowTextW(a0: *mut c_void, a1: *mut u16) -> i32;
    pub fn SetWindowTheme(a0: *mut c_void, a1: *mut u16, a2: *mut u16) -> i32;
    pub fn ShellExecuteW(
        a0: *mut c_void,
        a1: *mut u16,
        a2: *mut u16,
        a3: *mut u16,
        a4: *mut u16,
        a5: i32,
    ) -> *mut c_void;
    pub fn ShowScrollBar(a0: *mut c_void, a1: i32, a2: i32) -> i32;
    pub fn ShowWindow(a0: *mut c_void, a1: i32) -> i32;
    pub fn ShowWindowAsync(a0: *mut c_void, a1: i32) -> i32;
    pub fn SizeofResource(a0: *mut c_void, a1: *mut c_void) -> u32;
    pub fn StartDocW(a0: *mut c_void, a1: *mut _DOCINFOW) -> i32;
    pub fn StartPage(a0: *mut c_void) -> i32;
    pub fn StrStrIW(a0: *mut u16, a1: *mut u16) -> *mut u16;
    pub fn StretchBlt(
        a0: *mut c_void,
        a1: i32,
        a2: i32,
        a3: i32,
        a4: i32,
        a5: *mut c_void,
        a6: i32,
        a7: i32,
        a8: i32,
        a9: i32,
        a10: u32,
    ) -> i32;
    pub fn StretchDIBits(
        a0: *mut c_void,
        a1: i32,
        a2: i32,
        a3: i32,
        a4: i32,
        a5: i32,
        a6: i32,
        a7: i32,
        a8: i32,
        a9: *const c_void,
        a10: *const tagBITMAPINFO,
        a11: u32,
        a12: u32,
    ) -> i32;
    pub fn StringFromGUID2(a0: *const _GUID, a1: *mut u16, a2: i32) -> i32;
    pub fn SwapBuffers(a0: *mut c_void) -> i32;
    pub fn SystemParametersInfoW(a0: u32, a1: u32, a2: *mut c_void, a3: u32) -> i32;
    pub fn TerminateProcess(a0: *mut c_void, a1: u32) -> i32;
    pub fn TextOutW(a0: *mut c_void, a1: i32, a2: i32, a3: *mut u16, a4: i32) -> i32;
    pub fn TrackMouseEvent(a0: *mut tagTRACKMOUSEEVENT) -> i32;
    pub fn TrackPopupMenu(
        a0: *mut c_void,
        a1: u32,
        a2: i32,
        a3: i32,
        a4: i32,
        a5: *mut c_void,
        a6: *mut tagRECT,
    ) -> i32;
    pub fn TranslateMessage(a0: *mut tagMSG) -> i32;
    pub fn UpdateWindow(a0: *mut c_void) -> i32;
    pub fn WaitForMultipleObjects(a0: u32, a1: *mut *mut c_void, a2: i32, a3: u32) -> u32;
    pub fn WaitForSingleObject(a0: *mut c_void, a1: u32) -> u32;
    pub fn WideCharToMultiByte(
        a0: u32,
        a1: u32,
        a2: *mut u16,
        a3: i32,
        a4: *mut i8,
        a5: i32,
        a6: *mut i8,
        a7: *mut i32,
    ) -> i32;
    pub fn _beginthreadex(
        a0: *mut c_void,
        a1: u32,
        a2: *mut c_void,
        a3: *mut c_void,
        a4: u32,
        a5: *mut u32,
    ) -> usize;
    pub fn _close(a0: i32) -> i32;
    pub fn _commit(a0: i32) -> i32;
    pub fn _fdopen(a0: i32, a1: *mut i8) -> *mut c_void;
    pub fn _filelengthi64(a0: i32) -> i64;
    pub fn _fileno(a0: *mut c_void) -> i32;
    pub fn _fseeki64(a0: *mut c_void, a1: i64, a2: i32) -> i32;
    pub fn _ftelli64(a0: *mut c_void) -> i64;
    pub fn _get_osfhandle(a0: i32) -> isize;
    pub fn _open_osfhandle(a0: isize, a1: i32) -> i32;
    pub fn _snwprintf_s(a0: *mut u16, a1: usize, a2: usize, a3: *mut u16, ...) -> i32;
    pub fn _strdup(a0: *mut i8) -> *mut i8;
    pub fn _stricmp(a0: *mut i8, a1: *mut i8) -> i32;
    pub fn _strnicmp(a0: *mut i8, a1: *mut i8, a2: usize) -> i32;
    pub fn _strupr(a0: *mut i8) -> *mut i8;
    pub fn _wcsicmp(a0: *mut u16, a1: *mut u16) -> i32;
    pub fn _wcsnicmp(a0: *mut u16, a1: *mut u16, a2: usize) -> i32;
    pub fn _wcstoui64(a0: *mut u16, a1: *mut *mut u16, a2: i32) -> u64;
    pub fn _wfopen(a0: *mut u16, a1: *mut u16) -> *mut c_void;
    pub fn _wtof(a0: *mut u16) -> f64;
    pub fn abs(a0: i32) -> i32;
    pub fn atof(a0: *mut i8) -> f64;
    pub fn atoi(a0: *mut i8) -> i32;
    #[cfg(test)]
    pub fn bsearch(
        a0: *mut c_void,
        a1: *mut c_void,
        a2: usize,
        a3: usize,
        a4: *mut c_void,
    ) -> *mut c_void;
    pub fn calloc(a0: usize, a1: usize) -> *mut c_void;
    pub fn clock() -> i32;
    pub fn fclose(a0: *mut c_void) -> i32;
    pub fn feof(a0: *mut c_void) -> i32;
    pub fn ferror(a0: *mut c_void) -> i32;
    pub fn fflush(a0: *mut c_void) -> i32;
    pub fn fgetc(a0: *mut c_void) -> i32;
    pub fn fgets(a0: *mut i8, a1: i32, a2: *mut c_void) -> *mut i8;
    pub fn fprintf(a0: *mut c_void, a1: *mut i8, ...) -> i32;
    pub fn fputc(a0: i32, a1: *mut c_void) -> i32;
    pub fn fputs(a0: *mut i8, a1: *mut c_void) -> i32;
    pub fn fread(a0: *mut c_void, a1: usize, a2: usize, a3: *mut c_void) -> usize;
    pub fn free(a0: *mut c_void);
    pub fn fseek(a0: *mut c_void, a1: i32, a2: i32) -> i32;
    pub fn ftell(a0: *mut c_void) -> i32;
    pub fn fwrite(a0: *mut c_void, a1: usize, a2: usize, a3: *mut c_void) -> usize;
    pub fn isalnum(a0: i32) -> i32;
    pub fn isalpha(a0: i32) -> i32;
    pub fn isdigit(a0: i32) -> i32;
    pub fn isspace(a0: i32) -> i32;
    pub safe fn iswctype(a0: u16, a1: u16) -> i32;
    pub fn isxdigit(a0: i32) -> i32;
    pub fn ldexp(a0: f64, a1: i32) -> f64;
    pub fn localtime(a0: *mut i64) -> *mut tm;
    pub fn lstrlenW(a0: *mut u16) -> i32;
    pub fn malloc(a0: usize) -> *mut c_void;
    pub fn memchr(a0: *mut c_void, a1: i32, a2: usize) -> *mut c_void;
    pub fn memcmp(a0: *const c_void, a1: *const c_void, a2: usize) -> i32;
    pub fn memcpy(a0: *mut c_void, a1: *const c_void, a2: usize) -> *mut c_void;
    pub fn memmove(a0: *mut c_void, a1: *const c_void, a2: usize) -> *mut c_void;
    pub fn memset(a0: *mut c_void, a1: i32, a2: usize) -> *mut c_void;
    #[cfg(test)]
    pub fn qsort(a0: *mut c_void, a1: usize, a2: usize, a3: *mut c_void);
    pub fn realloc(a0: *mut c_void, a1: usize) -> *mut c_void;
    // SAFETY: the CRT accepts all pairs of floating point values. Invalid
    // operands produce a domain error and NaN. No pointers or ownership cross.
    pub safe fn remainder(value: f64, divisor: f64) -> f64;
    pub fn snprintf(a0: *mut i8, a1: usize, a2: *mut i8, ...) -> i32;
    pub fn sscanf(a0: *mut i8, a1: *mut i8, ...) -> i32;
    pub fn strcat(a0: *mut i8, a1: *mut i8) -> *mut i8;
    pub fn strchr(a0: *mut i8, a1: i32) -> *mut i8;
    pub fn strcmp(a0: *const i8, a1: *const i8) -> i32;
    pub fn strcpy(a0: *mut i8, a1: *mut i8) -> *mut i8;
    pub fn strcpy_s(a0: *mut i8, a1: usize, a2: *mut i8) -> i32;
    pub fn strcspn(a0: *mut i8, a1: *mut i8) -> usize;
    pub fn strftime(a0: *mut i8, a1: usize, a2: *mut i8, a3: *mut tm) -> usize;
    pub fn strlen(a0: *const i8) -> usize;
    pub fn strncmp(a0: *mut i8, a1: *mut i8, a2: usize) -> i32;
    pub fn strnlen(a0: *mut i8, a1: usize) -> usize;
    pub fn strpbrk(a0: *mut i8, a1: *mut i8) -> *mut i8;
    pub fn strrchr(a0: *mut i8, a1: i32) -> *mut i8;
    pub fn strspn(a0: *mut i8, a1: *mut i8) -> usize;
    pub fn strstr(a0: *mut i8, a1: *mut i8) -> *mut i8;
    pub fn strtod(a0: *const i8, a1: *mut *mut i8) -> f64;
    pub fn strtok_s(a0: *mut i8, a1: *mut i8, a2: *mut *mut i8) -> *mut i8;
    pub fn strtol(a0: *mut i8, a1: *mut *mut i8, a2: i32) -> i32;
    pub fn strtoul(a0: *mut i8, a1: *mut *mut i8, a2: i32) -> u32;
    pub fn swprintf(a0: *mut u16, a1: usize, a2: *mut u16, ...) -> i32;
    pub fn swprintf_s(a0: *mut u16, a1: usize, a2: *mut u16, ...) -> i32;
    pub fn time(a0: *mut i64) -> i64;
    pub fn tolower(a0: i32) -> i32;
    pub fn toupper(a0: i32) -> i32;
    pub fn towlower(a0: u16) -> u16;
    pub fn towupper(a0: u16) -> u16;
    pub fn wcscat(a0: *mut u16, a1: *mut u16) -> *mut u16;
    pub fn wcschr(a0: *mut u16, a1: u16) -> *mut u16;
    pub fn wcscmp(a0: *mut u16, a1: *mut u16) -> i32;
    pub fn wcscpy(a0: *mut u16, a1: *mut u16) -> *mut u16;
    pub fn wcscspn(a0: *mut u16, a1: *mut u16) -> usize;
    pub fn wcslen(a0: *mut u16) -> usize;
    pub fn wcsncmp(a0: *mut u16, a1: *mut u16, a2: usize) -> i32;
    pub fn wcsncpy_s(a0: *mut u16, a1: usize, a2: *mut u16, a3: usize) -> i32;
    pub fn wcspbrk(a0: *mut u16, a1: *mut u16) -> *mut u16;
    pub fn wcsrchr(a0: *mut u16, a1: u16) -> *mut u16;
    pub fn wcsspn(a0: *mut u16, a1: *mut u16) -> usize;
    pub fn wcsstr(a0: *mut u16, a1: *mut u16) -> *mut u16;
    pub fn wcstod(a0: *mut u16, a1: *mut *mut u16) -> f64;
    pub fn wcstok_s(a0: *mut u16, a1: *mut u16, a2: *mut *mut u16) -> *mut u16;
    pub fn wcstol(a0: *mut u16, a1: *mut *mut u16, a2: i32) -> i32;
    pub fn wcstoul(a0: *mut u16, a1: *mut *mut u16, a2: i32) -> u32;
    pub fn wglGetProcAddress(a0: *mut i8) -> *mut c_void;
    pub fn wmemcpy(a0: *mut u16, a1: *mut u16, a2: usize) -> *mut u16;
    pub static CLSID_WICImagingFactory2: _GUID;
    pub static GUID_ContainerFormatJpeg: _GUID;
    pub static GUID_ContainerFormatPng: _GUID;
    pub static GUID_WICPixelFormat24bppBGR: _GUID;
    pub static GUID_WICPixelFormat32bppBGRA: _GUID;
    pub static GUID_WICPixelFormat32bppPBGRA: _GUID;
    pub static IID_IMFTransform: _GUID;
    pub static IID_IWICImagingFactory: _GUID;
    pub static MFMediaType_Video: _GUID;
    pub static MFT_CATEGORY_VIDEO_ENCODER: _GUID;
    pub static MFVideoFormat_H264: _GUID;
    pub static MFVideoFormat_NV12: _GUID;
    pub static MFVideoFormat_VP90: _GUID;
    pub static MF_MT_AVG_BITRATE: _GUID;
    pub static MF_MT_FRAME_RATE: _GUID;
    pub static MF_MT_FRAME_SIZE: _GUID;
    pub static MF_MT_INTERLACE_MODE: _GUID;
    pub static MF_MT_MAJOR_TYPE: _GUID;
    pub static MF_MT_PIXEL_ASPECT_RATIO: _GUID;
    pub static MF_MT_SUBTYPE: _GUID;
}

use core::sync::atomic::{AtomicI32, Ordering};

/// Pair reads of worker state with the interlocked writes below.
#[inline]
pub unsafe fn load_shared(p: *mut i32) -> i32 {
    AtomicI32::from_ptr(p).load(Ordering::Acquire)
}
#[inline]
pub unsafe fn _InterlockedExchange(p: *mut i32, value: i32) -> i32 {
    AtomicI32::from_ptr(p).swap(value, Ordering::SeqCst)
}

#[inline]
pub fn ceil(x: f64) -> f64 {
    x.ceil()
}

#[inline]
pub fn floor(x: f64) -> f64 {
    x.floor()
}

#[inline]
pub fn round(x: f64) -> f64 {
    x.round()
}

#[inline]
pub fn fabs(x: f64) -> f64 {
    x.abs()
}

#[inline]
pub fn sqrt(x: f64) -> f64 {
    x.sqrt()
}

#[inline]
pub fn fmin(x: f64, y: f64) -> f64 {
    x.min(y)
}

#[inline]
pub fn fmax(x: f64, y: f64) -> f64 {
    x.max(y)
}

#[inline]
pub fn acos(x: f64) -> f64 {
    x.acos()
}

#[inline]
pub fn asin(x: f64) -> f64 {
    x.asin()
}

#[inline]
pub fn atan(x: f64) -> f64 {
    x.atan()
}

#[inline]
pub fn cos(x: f64) -> f64 {
    x.cos()
}

#[inline]
pub fn exp(x: f64) -> f64 {
    x.exp()
}

#[inline]
pub fn exp2(x: f64) -> f64 {
    x.exp2()
}

#[inline]
pub fn log(x: f64) -> f64 {
    x.ln()
}

#[inline]
pub fn log2(x: f64) -> f64 {
    x.log2()
}

#[inline]
pub fn nearbyint(x: f64) -> f64 {
    x.round_ties_even()
}

#[inline]
pub fn sin(x: f64) -> f64 {
    x.sin()
}

#[inline]
pub fn tan(x: f64) -> f64 {
    x.tan()
}

#[inline]
pub fn tanh(x: f64) -> f64 {
    x.tanh()
}

#[inline]
pub fn trunc(x: f64) -> f64 {
    x.trunc()
}

#[inline]
pub fn atan2(x: f64, y: f64) -> f64 {
    x.atan2(y)
}

#[inline]
pub fn copysign(x: f64, y: f64) -> f64 {
    x.copysign(y)
}

#[inline]
pub fn fmod(x: f64, y: f64) -> f64 {
    x % y
}

#[inline]
pub fn hypot(x: f64, y: f64) -> f64 {
    x.hypot(y)
}

#[inline]
pub fn pow(x: f64, y: f64) -> f64 {
    x.powf(y)
}

/// A single COM reference. NonNull prevents sending an apartment-bound
/// interface to another thread. A borrowed raw pointer never transfers it.
pub(crate) struct Com<T>(std::ptr::NonNull<T>);

impl<T> Com<T> {
    /// # Safety
    /// The pointer must be null or a valid COM interface with one owned
    /// reference. Keep its apartment initialized until this owner is dropped.
    pub(crate) unsafe fn from_raw(p: *mut T) -> Option<Self> {
        std::ptr::NonNull::new(p).map(Self)
    }

    pub(crate) fn ptr(&self) -> *mut T {
        self.0.as_ptr()
    }

    pub(crate) fn into_raw(self) -> *mut T {
        std::mem::ManuallyDrop::new(self).ptr()
    }
}

/// A borrowed interface. It holds no extra reference and cannot cross
/// threads or outlive the owner that keeps its apartment initialized.
pub(crate) struct ComRef<'a, T> {
    ptr: std::ptr::NonNull<T>,
    owner: std::marker::PhantomData<&'a Com<T>>,
}

impl<T> Com<T> {
    pub(crate) fn lend(&self) -> ComRef<'_, T> {
        ComRef {
            ptr: self.0,
            owner: std::marker::PhantomData,
        }
    }
}

impl<'a, T> ComRef<'a, T> {
    /// # Safety
    /// p must be null or a reference to the indicated COM interface in
    /// this apartment. Its owner must keep both alive throughout 'a.
    pub(crate) unsafe fn from_raw(p: *mut T) -> Option<Self> {
        Some(Self {
            ptr: std::ptr::NonNull::new(p)?,
            owner: std::marker::PhantomData,
        })
    }
    pub(crate) fn ptr(&self) -> *mut T {
        self.ptr.as_ptr()
    }
}

impl<T> Drop for Com<T> {
    fn drop(&mut self) {
        let object = self.ptr().cast::<IUnknown>();
        // SAFETY: COM guarantees this prefix on every interface vtable.
        // Only from_raw can create an owner and it transfers one reference.
        unsafe {
            ((*(*object).lpVtbl).Release)(object);
        }
    }
}

/// Balances a successful CoInitializeEx on the same thread, including S_FALSE.
/// A thread already initialized in a different mode retains its own apartment.
#[must_use]
pub(crate) struct ComApartment {
    initialized: bool,
    thread: std::marker::PhantomData<std::rc::Rc<()>>,
}

impl ComApartment {
    /// A caller in a pre-existing STA can still use Media Foundation.
    /// Only uninitialize an apartment when this call acquired a reference.
    pub(crate) fn multithreaded() -> Option<Self> {
        Self::initialize(COINIT_MULTITHREADED as u32)
    }
    pub(crate) fn try_single_threaded() -> Option<Self> {
        Self::initialize(COINIT_APARTMENTTHREADED as u32)
    }
    fn initialize(mode: u32) -> Option<Self> {
        const RPC_E_CHANGED_MODE: i32 = 0x80010106_u32 as i32;
        // SAFETY: the reserved parameter is null and the owner cannot move
        // to another thread between initialization and cleanup.
        let status = unsafe { CoInitializeEx(std::ptr::null_mut(), mode) };
        if status < 0 && status != RPC_E_CHANGED_MODE {
            return None;
        }
        Some(Self {
            initialized: status >= 0,
            thread: std::marker::PhantomData,
        })
    }

    pub(crate) fn single_threaded() -> Self {
        // SAFETY: the reserved parameter is null. Calls and cleanup are
        // paired by this non-transferable owner.
        let initialized =
            unsafe { CoInitializeEx(std::ptr::null_mut(), COINIT_APARTMENTTHREADED as u32) } >= 0;
        Self {
            initialized,
            thread: std::marker::PhantomData,
        }
    }
}

impl Drop for ComApartment {
    fn drop(&mut self) {
        if self.initialized {
            // SAFETY: this owner represents one successful call on this thread.
            unsafe {
                CoUninitialize();
            }
        }
    }
}
